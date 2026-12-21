//! Alias elimination (`reduce_vars`) during reduction.
//!
//! Replaces reads of never-reassigned local alias bindings (`var b = a`) with
//! their never-reassigned target binding when the target is already initialized,
//! unshadowed at every read site (respecting mangled names and moved functions),
//! and profitable in size.
//!
//! Reads of a `this` alias (`var self = this`) in the function that declares
//! it become `this` (`resolve_this_aliases`).
//!
//! ```js
//! // Before
//! function m(ctx) {
//!   var a = ctx.i(1);
//!   function g(o) { return (0, a.f)(o); }
//!   var b = a;
//!   function h(o) { return (0, b.f)(o); }
//!   return [g, h];
//! }
//!
//! // After
//! function m(ctx) {
//!   var a = ctx.i(1);
//!   return [function(o) { return (0, a.f)(o); }, function(o) { return (0, a.f)(o); }];
//! }
//! ```

use std::cell::OnceCell;

use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_ecma_ast::{
    ArgumentData, Ast, AstUtf8, CallExpression, ClassElementData, Expr, ExprData,
    IdentifierReference, MethodDefinitionKind, NodeId, NodeKind, NodeKindData, ScopeId, Stmt,
    SymbolId, VariableKind, Visit, VisitWith,
};
use swc_next_ecma_semantic::{
    Declaration, ReferenceId, Semantic, SymbolFlags,
    scope::{ScopeFlags, ScopeKind},
};

use super::{Context, Declarations, Declarator, Reduction, reads_follow};
use crate::{
    compress::{
        annotations::{PURE_ANNOTATIONS, annotated_before, has_annotation},
        effects::may_have_side_effects,
        iife,
        order::TreeOrder,
        parameters_end,
        value::skip_parentheses,
    },
    id_set::IdSet,
    mangle::{ExtraSite, Renames},
};

/// A scope can contain many calls through aliases. Index its printed
/// names once and keep all bindings that share a name.
#[derive(Default)]
pub(super) struct AliasScopes<'a> {
    bindings: FxHashMap<ScopeId, Vec<(&'a str, SymbolId)>>,
    conditional_blocks: OnceCell<IdSet<NodeId>>,
    guarded_switches: FxHashMap<NodeId, bool>,
}

/// Maximum number of alias hops followed (`c -> b -> a`).
const MAX_ALIAS_CHAIN: usize = 8;

/// Target binding kinds that can be referenced directly in place of an alias.
const ALLOWED_TARGET_FLAGS: SymbolFlags = SymbolFlags::FUNCTION
    .union(SymbolFlags::FUNCTION_SCOPED_VAR)
    .union(SymbolFlags::BLOCK_SCOPED_VAR)
    .union(SymbolFlags::CONST_VAR)
    .union(SymbolFlags::PARAMETER)
    .union(SymbolFlags::CATCH_VAR)
    .union(SymbolFlags::CLASS)
    .union(SymbolFlags::FUNCTION_EXPRESSION)
    .union(SymbolFlags::CLASS_EXPRESSION);

/// An eliminated alias read to be renamed to its target's final printed name.
#[derive(Clone, Copy)]
pub(in crate::compress) struct AliasedRead {
    pub(in crate::compress) node: NodeId,
    pub(in crate::compress) target: SymbolId,
    pub(in crate::compress) target_name: AstUtf8,
}

#[derive(Clone, Copy)]
struct AliasCandidate {
    symbol: SymbolId,
    binding: NodeId,
    declarator: Declarator,
    init_ref: ReferenceId,
    direct_target: SymbolId,
}

impl Declarations {
    /// Append alias target reads for the original scopes and possible function
    /// move destinations. On entry, `reads` holds the free reads from
    /// `MovedFunctions::plan`.
    #[inline(never)]
    pub(in crate::compress) fn alias_references(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        reads: &mut Vec<ExtraSite>,
    ) {
        let (semantic, in_function, not_read_only) =
            (context.semantic, context.in_function, context.not_read_only);
        // Only moves that capture an alias can add sites for its targets.
        let mut moved = Vec::new();
        if !reads.is_empty() {
            let mut aliases = IdSet::with_capacity(semantic.symbol_count());
            for &(alias, _, _) in &self.ident_declarators {
                aliases.insert(alias);
            }
            moved.extend(
                reads
                    .iter()
                    .filter(|site| aliases.contains(site.symbol))
                    .map(|site| (site.scope, site.symbol)),
            );
            moved.sort_unstable_by_key(|&(scope, id)| (id.index(), scope.index()));
            moved.dedup();
        }
        for &(alias, init_id, _) in &self.ident_declarators {
            if !in_function.contains(alias) || not_read_only.contains(alias) {
                continue;
            }
            let uses = semantic.uses(alias);
            if uses.is_empty() {
                continue;
            }
            let home = semantic.scope_of_symbol(alias);
            let Some(first_nested) = uses
                .iter()
                .position(|&id| semantic.reference(id).scope != home)
            else {
                continue;
            };
            let start = moved.partition_point(|&(_, id)| id.index() < alias.index());
            let end = start + moved[start..].partition_point(|&(_, id)| id == alias);
            let mut cur_init_id = init_id;
            for hop in 0..MAX_ALIAS_CHAIN {
                let Some(target) = semantic
                    .reference_of(cur_init_id)
                    .and_then(|id| semantic.reference(id).symbol)
                else {
                    break;
                };
                if target == alias
                    || !in_function.contains(target)
                    || not_read_only.contains(target)
                    || !semantic
                        .symbol_flags(target)
                        .intersects(ALLOWED_TARGET_FLAGS)
                {
                    break;
                }
                let mut last_scope = home;
                for &id in &uses[first_nested..] {
                    let scope = semantic.reference(id).scope;
                    if scope != home && scope != last_scope {
                        reads.push(ExtraSite::new(scope, target));
                        last_scope = scope;
                    }
                }
                for &(scope, _) in &moved[start..end] {
                    reads.push(ExtraSite::new(scope, target));
                }
                if hop + 1 == MAX_ALIAS_CHAIN {
                    break;
                }
                let binding = semantic
                    .declaration(semantic.symbol_declaration(target))
                    .node;
                let Some(next) = self.declarator(target, binding) else {
                    break;
                };
                let Some(next_init) = next.init else {
                    break;
                };
                let ExprData::IdentifierReference(ident) =
                    ast.expr_data(skip_parentheses(ast, next_init))
                else {
                    break;
                };
                cur_init_id = ident.node_id();
            }
        }
    }
}

impl Reduction {
    /// Resolves local read-only aliases of never-reassigned bindings after
    /// dead-code, unused, constant-inlining, wrapper-inlining, and function-move
    /// analyses have converged.
    pub(super) fn resolve_aliases(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        shorthand_values: &mut Option<IdSet<NodeId>>,
    ) {
        if declarations.ident_declarators.is_empty() {
            return;
        }
        let semantic = context.semantic;
        let has_comments = !ast.comments().is_empty();
        let has_dynamic = !context.dynamic.is_empty();
        let mut candidates: Vec<AliasCandidate> = Vec::new();
        let mut uses_buf: Vec<ReferenceId> = Vec::new();

        for &(_, init_node, idx) in &declarations.ident_declarators {
            let (symbol, binding, declarator) = declarations.declarator_list[idx as usize];
            if self.moved.has_moved_use(init_node)
                || self.inlined_set.contains(init_node)
                || context.globals_filter.contains(init_node)
            {
                continue;
            }
            if declarator.in_loop_head
                || !context.in_function.contains(symbol)
                || self.removed_symbols.contains(symbol)
                || self.inlined_symbols.contains(symbol)
                || self.moved.blocks_collapse(binding)
            {
                continue;
            }
            let flags = semantic.symbol_flags(symbol);
            if !flags.intersects(
                SymbolFlags::FUNCTION_SCOPED_VAR
                    | SymbolFlags::BLOCK_SCOPED_VAR
                    | SymbolFlags::CONST_VAR,
            ) || flags.intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
            {
                continue;
            }
            if matches!(
                ast.get_wtf8(semantic.symbol_name(symbol)).as_bytes(),
                b"arguments" | b"__proto__"
            ) {
                continue;
            }
            let mut decls = semantic.declarations(symbol);
            let (Some(decl), None) = (decls.next(), decls.next()) else {
                continue;
            };
            if decl.node != binding || (has_dynamic && context.dynamic.contains(semantic, symbol)) {
                continue;
            }
            let dominates = match declarator.kind {
                VariableKind::Var => declarations.top_level.contains(declarator.holder.node_id()),
                VariableKind::Let | VariableKind::Const => {
                    ast.node_kind(semantic.scope(decl.scope).node) != NodeKind::SwitchStatement
                        && !declarations.blocks_function(ast, semantic.symbol_name(symbol))
                }
                _ => false,
            };
            if !dominates {
                continue;
            }
            if has_comments {
                let removed = ast.span(declarator.node.node_id());
                let start = ast.span(declarator.holder.node_id()).start;
                if has_annotation(ast, removed) || annotated_before(ast, start, &PURE_ANNOTATIONS) {
                    continue;
                }
            }
            let Some(init_ref) = semantic.reference_of(init_node) else {
                continue;
            };
            if self.is_removed(init_ref) {
                continue;
            }
            let Some(direct_target) = semantic.reference(init_ref).symbol else {
                continue;
            };
            if direct_target == symbol {
                continue;
            }
            uses_buf.clear();
            uses_buf.extend(self.live_uses(semantic, symbol));
            if uses_buf.is_empty() {
                continue;
            }
            let all_valid_reads = uses_buf.iter().all(|&id| {
                let reference = semantic.reference(id);
                reference.symbol == Some(symbol)
                    && reference.flags.is_read_only()
                    && ast.node_kind(reference.node) == NodeKind::IdentifierReference
                    && !declarations.deleted.contains(reference.node)
                    && !self.inlined_set.contains(reference.node)
                    && !self.moved.has_moved_use(reference.node)
                    && (!has_dynamic || !context.dynamic.shadows(reference.scope))
            });
            if !all_valid_reads {
                continue;
            }
            if !reads_follow(
                ast,
                context,
                self.moved.targets_lookup(),
                &self.removed_references,
                &uses_buf,
                symbol,
                decl.scope,
                declarator.extent,
            ) {
                continue;
            }
            candidates.push(AliasCandidate {
                symbol,
                binding,
                declarator,
                init_ref,
                direct_target,
            });
        }

        if candidates.is_empty() {
            return;
        }

        // Process downstream aliases before upstream aliases (reverse tree order
        // is guaranteed topological because every valid hop requires `reads_follow`).
        candidates.sort_unstable_by_key(|a| std::cmp::Reverse(a.declarator.extent.start));
        let mut candidate_by_symbol: FxHashMap<SymbolId, usize> =
            FxHashMap::with_capacity_and_hasher(candidates.len(), Default::default());
        for (index, cand) in candidates.iter().enumerate() {
            candidate_by_symbol.insert(cand.symbol, index);
        }

        let mut remaining_inline = IdSet::default();
        for cand in &self.inline_candidates {
            remaining_inline.insert(cand.symbol);
        }
        let mut wrappers = IdSet::default();
        for cand in &self.wrapper_candidates {
            wrappers.insert(cand.symbol);
        }

        let mut resolved_through = IdSet::default();
        let mut target_read_only: FxHashMap<SymbolId, bool> = FxHashMap::default();
        let mut surviving_uses: Vec<ReferenceId> = Vec::new();
        let mut hops: Vec<(SymbolId, ReferenceId)> = Vec::with_capacity(MAX_ALIAS_CHAIN);
        let mut bypassed: Vec<SymbolId> = Vec::with_capacity(MAX_ALIAS_CHAIN + 1);

        for idx in 0..candidates.len() {
            let cand = candidates[idx];
            if self.removed_symbols.contains(cand.symbol)
                || self.alias_targets.contains(cand.symbol)
            {
                continue;
            }
            surviving_uses.clear();
            for id in self.live_uses(semantic, cand.symbol) {
                if !self.alias_removed_refs.contains(id) {
                    surviving_uses.push(id);
                }
            }
            if surviving_uses.is_empty() {
                // Intermediate alias whose only uses were child aliases that
                // already resolved past it to an initialized target.
                if resolved_through.contains(cand.symbol) {
                    self.removed_symbols.insert(cand.symbol);
                    self.removed.insert(cand.binding);
                    self.constant_bindings.insert(cand.binding);
                    self.alias_removed_refs.insert(cand.init_ref);
                }
                continue;
            }

            hops.clear();
            bypassed.clear();
            bypassed.push(cand.symbol);
            let mut cur_target = cand.direct_target;
            let mut cur_init_ref = cand.init_ref;
            for _ in 0..MAX_ALIAS_CHAIN {
                hops.push((cur_target, cur_init_ref));
                if let Some(&next_idx) = candidate_by_symbol.get(&cur_target) {
                    let next = candidates[next_idx];
                    if !self.removed_symbols.contains(next.symbol)
                        && !bypassed.contains(&next.symbol)
                    {
                        bypassed.push(next.symbol);
                        cur_target = next.direct_target;
                        cur_init_ref = next.init_ref;
                        continue;
                    }
                }
                break;
            }

            let Some(b_name_str) = printed_name(ast, semantic, context.renames, cand.symbol) else {
                continue;
            };
            let b_len = b_name_str.len();
            let b_orig = ast.get_wtf8(semantic.symbol_name(cand.symbol)).as_bytes();
            let b_keeps_key = b_name_str.as_bytes() == b_orig;
            let reads = surviving_uses.len();

            // Prefer the furthest (root) valid target in the chain; fall back to
            // a closer target if the root is shadowed or fails the cost guard.
            for (hop_pos, &(target, target_init_ref)) in hops.iter().enumerate().rev() {
                let Some((target_decl, target_name)) = self.check_target(
                    ast,
                    context,
                    declarations,
                    &remaining_inline,
                    &wrappers,
                    &mut target_read_only,
                    target,
                    target_init_ref,
                    &surviving_uses,
                ) else {
                    continue;
                };
                let target_str = ast.get_utf8(target_name);
                let a_len = target_str.len();

                let shorthand_penalty = if b_keeps_key && target_str != b_name_str {
                    let values =
                        shorthand_values.get_or_insert_with(|| collect_shorthand_values(ast));
                    let count = surviving_uses
                        .iter()
                        .filter(|&&id| values.contains(semantic.reference(id).node))
                        .count();
                    count.saturating_mul(b_len + 1)
                } else {
                    0
                };
                let new_cost = reads
                    .saturating_mul(a_len)
                    .saturating_add(shorthand_penalty);
                let limit = reads
                    .saturating_mul(b_len)
                    .saturating_add(b_len)
                    .saturating_add(a_len)
                    .saturating_add(2);
                if new_cost > limit {
                    continue;
                }

                let shadowed = surviving_uses.iter().any(|&use_id| {
                    let read_scope = semantic.reference(use_id).scope;
                    self.is_shadowed_at(
                        ast,
                        context,
                        declarations,
                        read_scope,
                        target_decl.scope,
                        target_str,
                        cand.symbol,
                    )
                });
                if shadowed {
                    continue;
                }

                // Accept `cand.symbol -> target`.
                self.removed_symbols.insert(cand.symbol);
                self.removed.insert(cand.binding);
                self.constant_bindings.insert(cand.binding);
                self.alias_removed_refs.insert(cand.init_ref);
                self.alias_targets.insert(target);
                for &intermediate in &bypassed[1..=hop_pos] {
                    resolved_through.insert(intermediate);
                }
                let entry = self.alias_target_reads.entry(target).or_default();
                entry.reserve(surviving_uses.len());
                self.alias_reads.reserve(surviving_uses.len());
                for &use_id in &surviving_uses {
                    entry.push(use_id);
                    self.alias_reads.push(AliasedRead {
                        node: semantic.reference(use_id).node,
                        target,
                        target_name,
                    });
                }
                break;
            }
        }
    }

    /// The arguments of the calls that can become the body of their callee:
    /// a function that moves to its call or a function expression called in
    /// place. Parameter inlining moves an alias argument into that body, and
    /// then the alias can collapse; a `this` argument does not move.
    fn inlined_call_arguments(&self, ast: &Ast<'_>, declarations: &Declarations) -> IdSet<NodeId> {
        let mut arguments = IdSet::default();
        let mut add = |call: CallExpression, callee: Expr| {
            if !iife::has_inlinable_body(ast, callee) {
                return;
            }
            for id in call.arguments(ast).iter() {
                if let ArgumentData::Expr(argument) =
                    ast.argument_data(ast.get_node_in_sub_range(id))
                {
                    arguments.insert(skip_parentheses(ast, argument).node_id());
                }
            }
        };
        if let Some((_, uses)) = self.moved.moved_uses() {
            for callee_call in &declarations.callee_calls {
                if let Some(&function) = uses.get(&callee_call.callee) {
                    add(callee_call.call, function);
                }
            }
        }
        for call in &declarations.iife_calls {
            add(call.call, skip_parentheses(ast, call.call.callee(ast)));
        }
        arguments
    }

    /// Replaces the reads of never-reassigned local aliases of `this`
    /// (`var self = this`) with `this` when that is not longer, and removes
    /// their declarators.
    ///
    /// Only reads in the function that declares the alias qualify, outside
    /// nested functions, arrows, and classes: a value that holds a read can
    /// move into another function, where `this` would mean another value.
    pub(super) fn resolve_this_aliases(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        shorthand_values: &mut Option<IdSet<NodeId>>,
    ) {
        if declarations.declarator_list.is_empty() {
            return;
        }
        let semantic = context.semantic;
        let has_comments = !ast.comments().is_empty();
        let has_dynamic = !context.dynamic.is_empty();
        let mut uses: Vec<ReferenceId> = Vec::new();
        let mut aliased: Vec<ReferenceId> = Vec::new();
        let mut inlined_arguments: Option<IdSet<NodeId>> = None;
        let mut constructors: FxHashMap<NodeId, Option<NodeId>> = FxHashMap::default();
        for &(symbol, binding, declarator) in &declarations.declarator_list {
            let Some(init) = declarator.init else {
                continue;
            };
            if !matches!(
                ast.expr_data(skip_parentheses(ast, init)),
                ExprData::ThisExpression(_)
            ) || declarator.in_loop_head
                || !context.in_function.contains(symbol)
                || self.removed_symbols.contains(symbol)
                || self.inlined_symbols.contains(symbol)
                || self.moved.blocks_collapse(binding)
            {
                continue;
            }
            let flags = semantic.symbol_flags(symbol);
            if !flags.intersects(
                SymbolFlags::FUNCTION_SCOPED_VAR
                    | SymbolFlags::BLOCK_SCOPED_VAR
                    | SymbolFlags::CONST_VAR,
            ) || flags.intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
                || matches!(
                    ast.get_wtf8(semantic.symbol_name(symbol)).as_bytes(),
                    b"arguments" | b"__proto__"
                )
            {
                continue;
            }
            let mut decls = semantic.declarations(symbol);
            let (Some(decl), None) = (decls.next(), decls.next()) else {
                continue;
            };
            if decl.node != binding
                || (has_dynamic && context.dynamic.contains(semantic, symbol))
                || in_derived_constructor(ast, semantic, decl.scope, &mut constructors)
            {
                continue;
            }
            let dominates = match declarator.kind {
                VariableKind::Var => declarations.top_level.contains(declarator.holder.node_id()),
                VariableKind::Let | VariableKind::Const => {
                    ast.node_kind(semantic.scope(decl.scope).node) != NodeKind::SwitchStatement
                        && !declarations.blocks_function(ast, semantic.symbol_name(symbol))
                }
                _ => false,
            };
            if !dominates {
                continue;
            }
            if has_comments {
                let removed = ast.span(declarator.node.node_id());
                let start = ast.span(declarator.holder.node_id()).start;
                if has_annotation(ast, removed) || annotated_before(ast, start, &PURE_ANNOTATIONS) {
                    continue;
                }
            }
            // Reads of an eliminated alias of the alias (`var me = self`)
            // now read `symbol`, and the initializer of that alias is gone.
            uses.clear();
            aliased.clear();
            for (id, is_aliased) in self.post_alias_live_uses(semantic, symbol) {
                if is_aliased {
                    aliased.push(id);
                } else {
                    uses.push(id);
                }
            }
            if uses.is_empty() && aliased.is_empty() {
                continue;
            }
            let count = uses.len() + aliased.len();
            let Some(name) = printed_name(ast, semantic, context.renames, symbol) else {
                continue;
            };
            let name_len = name.len();
            // `{ self }` becomes `{ self: this }`.
            let shorthand = if name.as_bytes()
                == ast.get_wtf8(semantic.symbol_name(symbol)).as_bytes()
            {
                let values = shorthand_values.get_or_insert_with(|| collect_shorthand_values(ast));
                uses.iter()
                    .chain(&aliased)
                    .filter(|&&id| values.contains(semantic.reference(id).node))
                    .count()
            } else {
                0
            };
            // The declarator `self=this,` is removed.
            let cost = (count * 4).saturating_add(shorthand * (name_len + 1));
            if cost > count * name_len + name_len + 6 {
                continue;
            }
            let inlined_arguments = inlined_arguments
                .get_or_insert_with(|| self.inlined_call_arguments(ast, declarations));
            let valid = uses.iter().chain(&aliased).all(|&id| {
                let reference = semantic.reference(id);
                reference.flags.is_read_only()
                    && !inlined_arguments.contains(reference.node)
                    && ast.node_kind(reference.node) == NodeKind::IdentifierReference
                    && !declarations.deleted.contains(reference.node)
                    && !self.inlined_set.contains(reference.node)
                    && !self.moved.has_moved_use(reference.node)
                    && (!has_dynamic || !context.dynamic.shadows(reference.scope))
                    && in_this_scope(semantic, reference.scope, decl.scope)
            });
            // `reads_follow` also checks that each read refers to the
            // symbol it gets. An aliased read refers to its eliminated alias,
            // and must also run after the declarator of `symbol`.
            let follows = |uses: &[ReferenceId], symbol: SymbolId| {
                reads_follow(
                    ast,
                    context,
                    self.moved.targets_lookup(),
                    &self.removed_references,
                    uses,
                    symbol,
                    decl.scope,
                    declarator.extent,
                )
            };
            if !valid
                || !follows(&uses, symbol)
                || !aliased.iter().all(|&id| {
                    semantic
                        .reference(id)
                        .symbol
                        .is_some_and(|alias| follows(&[id], alias))
                })
            {
                continue;
            }
            self.removed_symbols.insert(symbol);
            self.removed.insert(binding);
            self.constant_bindings.insert(binding);
            self.this_reads.reserve(count);
            for &id in uses.iter().chain(&aliased) {
                let node = semantic.reference(id).node;
                self.inlined_set.insert(node);
                self.this_reads.push(node);
            }
        }
    }

    /// Iterates the post-alias live uses of `symbol` as `(ref_id, is_aliased)`.
    /// Original uses that were removed as eliminated alias initializers are
    /// excluded, and reads redirected from eliminated aliases are appended.
    pub(in crate::compress) fn post_alias_live_uses<'s>(
        &'s self,
        semantic: &'s Semantic<'_>,
        symbol: SymbolId,
    ) -> impl Iterator<Item = (ReferenceId, bool)> + 's {
        let original = self
            .live_uses(semantic, symbol)
            .filter(|&id| !self.alias_removed_refs.contains(id))
            .map(|id| (id, false));
        let added = self
            .alias_target_reads
            .get(&symbol)
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .copied()
            .map(|id| (id, true));
        original.chain(added)
    }

    #[expect(clippy::too_many_arguments)]
    fn check_target(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        remaining_inline: &IdSet<SymbolId>,
        wrappers: &IdSet<SymbolId>,
        target_read_only: &mut FxHashMap<SymbolId, bool>,
        target: SymbolId,
        init_ref: ReferenceId,
        surviving_uses: &[ReferenceId],
    ) -> Option<(Declaration, AstUtf8)> {
        let semantic = context.semantic;
        if !context.in_function.contains(target)
            || self.removed_symbols.contains(target)
            || self.inlined_symbols.contains(target)
            || remaining_inline.contains(target)
            || wrappers.contains(target)
        {
            return None;
        }
        let flags = semantic.symbol_flags(target);
        if !flags.intersects(ALLOWED_TARGET_FLAGS)
            || flags.intersects(SymbolFlags::ANY_IMPORT | SymbolFlags::ANNEX_B_IF_FUNCTION)
        {
            return None;
        }
        let mut decls = semantic.declarations(target);
        let (Some(decl), None) = (decls.next(), decls.next()) else {
            return None;
        };
        if semantic.linked_symbols(target).nth(1).is_some() {
            return None;
        }
        if !context.dynamic.is_empty() && context.dynamic.contains(semantic, target) {
            return None;
        }
        if self.moved.is_moved_declarator(decl.node) {
            return None;
        }
        // Check never reassigned across all live uses (cached per target symbol
        // because `resolve_aliases` never modifies `removed_references`).
        if context.not_read_only.contains(target) {
            let read_only = *target_read_only.entry(target).or_insert_with(|| {
                self.live_uses(semantic, target)
                    .all(|id| semantic.reference(id).flags.is_read_only())
            });
            if !read_only {
                return None;
            }
        }
        // Sloppy-mode `arguments` can alias and mutate formal parameters.
        if flags.contains(SymbolFlags::PARAMETER)
            && context
                .own_arguments
                .contains(semantic.scope(decl.scope).node)
        {
            return None;
        }
        let target_name = target_printed_utf8(ast, context.renames, target, decl.node)?;
        if is_banned_target_name(ast.get_utf8(target_name)) {
            return None;
        }

        // Verify `target` is already initialized when `init_ref` runs, and that
        // replacing an alias with `target` cannot expose new single-use moves or
        // direct-call folds only on a second pass.
        if flags.contains(SymbolFlags::FUNCTION) {
            let scope = semantic.scope(decl.scope);
            if !scope.flags.contains(ScopeFlags::STRICT)
                && !matches!(
                    scope.kind,
                    ScopeKind::Function
                        | ScopeKind::FunctionBody
                        | ScopeKind::Global
                        | ScopeKind::Module
                )
            {
                return None;
            }
            if let Some(function) = declarations.function(target, decl.node) {
                let fn_node = function.node_id();
                if self.moved.is_moved_declaration(fn_node) || self.moved.has_function(fn_node) {
                    return None;
                }
            }
            if let Some(fn_idx) = declarations.function_index(target) {
                let has_callee_use = surviving_uses
                    .iter()
                    .any(|&id| declarations.callees.contains(semantic.reference(id).node));
                if has_callee_use {
                    if self.may_be_inlinable_function(ast, context, declarations, target) {
                        return None;
                    }
                    if context.options.side_effects
                        && self.alias_call_would_trim(
                            semantic,
                            declarations,
                            fn_idx,
                            surviving_uses,
                        )
                    {
                        return None;
                    }
                }
            }
        } else if flags.contains(SymbolFlags::FUNCTION_EXPRESSION) {
            // Bound throughout its own function expression body.
        } else if flags.contains(SymbolFlags::CLASS_EXPRESSION) {
            if !class_expr_initialized_at(
                ast,
                context.order,
                semantic.scope(decl.scope).node,
                semantic.reference(init_ref).node,
            ) {
                return None;
            }
        } else if flags.intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR) {
            let end = parameters_end(ast, semantic, context.order, decl.scope)?;
            if end != 0 && context.order.start(semantic.reference(init_ref).node) < end {
                return None;
            }
        } else if flags.contains(SymbolFlags::CLASS) {
            if ast.node_kind(semantic.scope(decl.scope).node) == NodeKind::SwitchStatement {
                return None;
            }
            let class = declarations.class(target, decl.node)?;
            let extent = context.order.extent(class.node_id());
            if !reads_follow(
                ast,
                context,
                self.moved.targets_lookup(),
                &self.removed_references,
                &[init_ref],
                target,
                decl.scope,
                extent,
            ) {
                return None;
            }
        } else {
            // `var`, `let`, or `const` statement declarator.
            let declarator = declarations.statement(target, decl.node)?;
            let dominates = match declarator.kind {
                VariableKind::Var => declarations.top_level.contains(declarator.holder.node_id()),
                VariableKind::Let | VariableKind::Const => {
                    ast.node_kind(semantic.scope(decl.scope).node) != NodeKind::SwitchStatement
                }
                _ => false,
            };
            if !dominates {
                return None;
            }
            if let Some(init) = declarator.init {
                let init_node = skip_parentheses(ast, init).node_id();
                if self.moved.has_function(init_node) {
                    return None;
                }
            }
            if !reads_follow(
                ast,
                context,
                self.moved.targets_lookup(),
                &self.removed_references,
                &[init_ref],
                target,
                decl.scope,
                declarator.extent,
            ) {
                return None;
            }
        }

        Some((decl, target_name))
    }

    /// Whether replacing an alias call with a direct call to `function_list[fn_idx]`
    /// could trigger trailing argument trimming on a second pass.
    fn alias_call_would_trim(
        &self,
        semantic: &Semantic<'_>,
        declarations: &Declarations,
        fn_idx: usize,
        surviving_uses: &[ReferenceId],
    ) -> bool {
        let (_, _, params) = declarations.function_list[fn_idx];
        if params.rest() == Some(None) {
            return false;
        }
        let needed = if params.rest().is_none() {
            params.needed(&declarations.param_symbols, params.len(), |sym| {
                !self.is_used(semantic, sym)
            })
        } else {
            params.len()
        };
        let mut callee_nodes = IdSet::default();
        for &id in surviving_uses {
            let node = semantic.reference(id).node;
            if declarations.callees.contains(node) {
                callee_nodes.insert(node);
            }
        }
        declarations
            .callee_calls
            .iter()
            .chain(&declarations.sequence_callee_calls)
            .any(|call| callee_nodes.contains(call.callee) && call.arguments() as usize > needed)
    }

    /// Return the shadows whose survival depends on collapse. A definite
    /// shadow already prevents a second-pass move and needs no check.
    pub(super) fn callee_alias_shadows<'a>(
        &self,
        ast: &'a Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        init: NodeId,
        (alias, call_scope): (SymbolId, ScopeId),
        scopes: &mut AliasScopes<'a>,
    ) -> Option<Vec<NodeId>> {
        let semantic = context.semantic;
        // Index printed captures once. A wide scope can have many bindings
        // and the callee can read the same capture thousands of times.
        let mut names = FxHashSet::default();
        let scope = self
            .moved
            .visit_callee_alias_reads(context, init, |id, bodies| {
                let reference = semantic.reference(id);
                if self.is_removed(id)
                    || self.inlined_set.contains(reference.node)
                    || self.alias_removed_refs.contains(id)
                {
                    return;
                }
                // Eliminating a local alias can turn its read into a capture.
                // Test both locality and the printed name on the final target.
                let redirected = self
                    .alias_reads
                    .binary_search_by_key(&reference.node, |read| read.node)
                    .ok()
                    .map(|i| self.alias_reads[i]);
                let symbol = redirected.map(|read| read.target).or(reference.symbol);
                if let Some(symbol) = symbol
                    && semantic.declarations(symbol).all(|decl| {
                        bodies
                            .iter()
                            .any(|body| body.contains(context.order.extent(decl.node)))
                    })
                {
                    return;
                }
                let name = redirected
                    .map(|read| ast.get_utf8(read.target_name))
                    .or_else(|| {
                        symbol
                            .and_then(|symbol| printed_name(ast, semantic, context.renames, symbol))
                    })
                    .unwrap_or_else(|| ast.get_utf8(semantic.reference_names()[id]));
                names.insert(name);
            })?;
        let mut blocked = |start, read, strict| {
            let pos = context.order.start(read);
            // A strict value cannot cross the call to a later read.
            if strict && pos >= context.order.extent(semantic.scope(call_scope).node).end {
                return true;
            }
            // A guarded list cannot absorb an outer initializer.
            let mut enclosing = Some(call_scope);
            while let Some(id) = enclosing {
                let block = semantic.scope(id);
                let extent = context.order.extent(block.node);
                if block.kind != ScopeKind::Block || start > extent.start {
                    break;
                }
                if extent.start <= pos && pos < extent.end {
                    let guarded = match ast.kind_data(block.node) {
                        NodeKindData::SwitchStatement(stmt) => *scopes
                            .guarded_switches
                            .entry(block.node)
                            .or_insert_with(|| {
                                self.guarded_switch(ast, context, declarations, stmt)
                            }),
                        _ => scopes
                            .conditional_blocks
                            .get_or_init(|| self.conditional_blocks(ast, declarations))
                            .contains(block.node),
                    };
                    if guarded {
                        return true;
                    }
                }
                enclosing = block.parent;
            }
            false
        };
        let mut shadows = Vec::new();
        let mut current = call_scope;
        while current != scope && !names.is_empty() {
            let bindings = scopes.bindings.entry(current).or_insert_with(|| {
                let mut entries: Vec<_> = semantic
                    .bindings(current)
                    .filter_map(|symbol| {
                        Some((
                            printed_name(ast, semantic, context.renames, symbol)?,
                            symbol,
                        ))
                    })
                    .collect();
                entries.sort_unstable_by_key(|&(name, _)| name);
                entries
            });
            for &(_, binding) in names.iter().flat_map(|&name| {
                let first = bindings.partition_point(|&(key, _)| key < name);
                bindings[first..]
                    .iter()
                    .take_while(move |&&(key, _)| key == name)
            }) {
                if binding == alias || self.is_binding_removed(context, declarations, binding) {
                    continue;
                }
                let node = semantic
                    .declaration(semantic.symbol_declaration(binding))
                    .node;
                // Extraction preserves the effects, but only an initializer
                // that needs its inferred name keeps the binding.
                let decl = declarations.statement(binding, node);
                if self.extracted.contains(node)
                    && let Some(init) = decl.and_then(|decl| decl.init)
                    && !crate::mangle::takes_name(
                        ast,
                        init,
                        context.options.keep_fn_names,
                        context.options.keep_class_names,
                    )
                {
                    continue;
                }
                let assigned =
                    decl.is_some_and(|decl| self.single_writes.has_declarator(decl.node.node_id()));
                let read = self.collapse_reads.get(&node).copied();
                if let Some(decl) = decl
                    && (read.is_some() || assigned)
                    && let block = semantic.scope(call_scope)
                    && block.kind == ScopeKind::Block
                    && let extent = context.order.extent(block.node)
                    && decl.extent.end <= extent.start
                {
                    // A separate assignment is a strict pending value too.
                    let value = if assigned {
                        self.live_uses(semantic, binding).find_map(|id| {
                            let write = semantic.reference(id).node;
                            let (_, read) = self.single_writes.sole_write(write)?;
                            Some((context.order.start(write), read, true))
                        })
                    } else {
                        read.zip(decl.init).map(|(read, init)| {
                            (decl.extent.end, read, may_have_side_effects(ast, init))
                        })
                    };
                    if let Some((start, read, strict)) = value {
                        // An assignment inside the block can move into the
                        // call, but its outer declarator is in a different
                        // statement list and stays in the output.
                        if (assigned && start >= extent.start && start < extent.end)
                            || (start <= extent.start && blocked(start, read, strict))
                        {
                            return None;
                        }
                    }
                }
                if read.is_some()
                    || self.collapse_pairs.contains_key(&node)
                    || self.collapse_groups.contains_key(&node)
                    || assigned
                {
                    shadows.push(node);
                    continue;
                }
                return None;
            }
            let Some(parent) = semantic.scope(current).parent else {
                break;
            };
            current = parent;
        }
        Some(shadows)
    }

    /// A switch with only a default or a known matching case can join
    /// the enclosing list. A runtime test keeps the cases conditional.
    fn guarded_switch(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        stmt: swc_next_ecma_ast::SwitchStatement,
    ) -> bool {
        let constant = |expr| self.constant(ast, context, declarations, expr);
        let disc = constant(stmt.discriminant(ast));
        for id in stmt.cases(ast).iter() {
            let Some(test) = ast.get_node_in_sub_range(id).test(ast) else {
                continue;
            };
            if !context.options.dead_code {
                return true;
            }
            let Some(equal) = disc
                .zip(constant(test))
                .and_then(|(a, b)| crate::compress::values_strict_eq(a, b))
            else {
                return true;
            };
            if equal {
                return false;
            }
        }
        false
    }

    /// Index conditional arms and exception boundaries only for calls
    /// with a possible shadow in an enclosing list.
    fn conditional_blocks(&self, ast: &Ast<'_>, declarations: &Declarations) -> IdSet<NodeId> {
        let mut blocks = IdSet::default();
        for &stmt in &declarations.try_statements {
            let body = stmt.block(ast);
            if let Some(handler) = stmt.handler(ast) {
                blocks.insert(body.node_id());
                blocks.insert(handler.node_id());
            }
            if let Some(finalizer) = stmt.finalizer(ast) {
                if !finalizer.body(ast).is_empty() {
                    blocks.insert(body.node_id());
                }
                if !body.body(ast).is_empty() {
                    blocks.insert(finalizer.node_id());
                }
            }
        }
        // A block after an early exit becomes a conditional arm too.
        for &(list, _) in &declarations.conditional_jump_lists {
            let mut guarded = false;
            for id in list.iter() {
                let node = ast.get_node_in_sub_range(id).node_id();
                if guarded && ast.node_kind(node) == NodeKind::BlockStatement {
                    blocks.insert(node);
                }
                guarded = matches!(ast.kind_data(node), NodeKindData::IfStatement(stmt)
                    if !self.branches_set.contains(node) && crate::compress::statements::always_jumps(ast, stmt.consequent(ast)));
            }
        }
        for &(node, _) in &declarations.branches {
            if let NodeKindData::IfStatement(stmt) = ast.kind_data(node)
                && !self.branches_set.contains(node)
            {
                blocks.insert(stmt.consequent(ast).node_id());
                if let Some(alt) = stmt.alternate(ast) {
                    blocks.insert(alt.node_id());
                }
            }
        }
        blocks
    }

    /// Whether `target_name` is shadowed by a surviving binding between
    /// `read_scope` and `target_scope` in the output AST (following moved
    /// functions to their target sites).
    #[expect(clippy::too_many_arguments)]
    fn is_shadowed_at(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        read_scope: ScopeId,
        target_scope: ScopeId,
        target_name: &str,
        eliminated_alias: SymbolId,
    ) -> bool {
        let semantic = context.semantic;
        let has_dynamic = !context.dynamic.is_empty();
        let mut current = read_scope;
        let targets = self.moved.targets_lookup();
        let mut moves = targets.map_or(0, |(_, map)| map.len());
        while current != target_scope {
            let scope = semantic.scope(current);
            if scope.kind == ScopeKind::With || (has_dynamic && context.dynamic.shadows(current)) {
                return true;
            }
            // A moved function declaration that keeps its name (with
            // `keep_fn_names` or live self-references) becomes a named function
            // expression whose name binds inside its own scope.
            if scope.kind == ScopeKind::Function
                && (context.options.keep_fn_names || self.moved.is_recursive(scope.node))
                && self.moved.is_moved_declaration(scope.node)
                && let NodeKindData::Function(function) = ast.kind_data(scope.node)
                && let Some(binding) = function.id(ast)
                && let Some(fn_sym) = semantic.symbol_of(binding.node_id())
                && printed_name(ast, semantic, context.renames, fn_sym)
                    .is_none_or(|name| name == target_name)
            {
                return true;
            }
            // A function or class expression's own name is bound in its scope
            // even when a parameter or declaration hides it from `bindings`.
            let own_name = match (scope.kind, ast.kind_data(scope.node)) {
                (ScopeKind::Function, NodeKindData::Function(function)) => function
                    .id(ast)
                    .and_then(|binding| semantic.symbol_of(binding.node_id()))
                    .filter(|&sym| semantic.scope_of_symbol(sym) == current),
                (ScopeKind::Class, NodeKindData::Class(class)) => class
                    .id(ast)
                    .and_then(|binding| semantic.symbol_of(binding.node_id()))
                    .filter(|&sym| semantic.scope_of_symbol(sym) == current),
                _ => None,
            };
            for binding in semantic.bindings(current).chain(own_name) {
                if binding == eliminated_alias
                    || self.is_binding_removed(context, declarations, binding)
                {
                    continue;
                }
                if printed_name(ast, semantic, context.renames, binding)
                    .is_none_or(|name| name == target_name)
                {
                    return true;
                }
            }
            if moves != 0
                && let Some((functions, map)) = targets
                && functions.contains(scope.node)
                && let Some(&target_ref) = map.get(&scope.node)
                && self
                    .moved
                    .has_moved_use(semantic.reference(target_ref).node)
            {
                moves -= 1;
                current = semantic.reference(target_ref).scope;
                continue;
            }
            let Some(parent) = scope.parent else {
                return true;
            };
            current = parent;
        }
        false
    }

    fn is_binding_removed(
        &self,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
    ) -> bool {
        if self.removed_symbols.contains(symbol) || self.inlined_symbols.contains(symbol) {
            return true;
        }
        let semantic = context.semantic;
        let flags = semantic.symbol_flags(symbol);
        if context.options.unused
            && (!context.options.keep_fn_names && flags.contains(SymbolFlags::FUNCTION_EXPRESSION)
                || !context.options.keep_class_names
                    && flags.contains(SymbolFlags::CLASS_EXPRESSION))
            && !self.is_used(semantic, symbol)
        {
            return true;
        }
        if self.moved.uses_len() != 0 {
            if flags.contains(SymbolFlags::FUNCTION) {
                let mut decls = semantic.declarations(symbol);
                if let (Some(decl), None) = (decls.next(), decls.next())
                    && let Some(function) = declarations.function(symbol, decl.node)
                    && self.moved.is_moved_declaration(function.node_id())
                {
                    return true;
                }
            }
            let mut decls = semantic.declarations(symbol);
            if let (Some(decl), None) = (decls.next(), decls.next())
                && self.moved.is_moved_declarator(decl.node)
            {
                return true;
            }
        }
        false
    }
}

/// Applies planned alias replacements directly to the AST reference nodes.
/// Must run after `Renames::apply` so mangled names are not overwritten.
pub(in crate::compress) fn apply_aliases(ast: &mut Ast<'_>, alias_reads: &[AliasedRead]) {
    for &aliased in alias_reads {
        if let NodeKindData::IdentifierReference(ident) = ast.kind_data(aliased.node) {
            ident.set_name(ast, aliased.target_name);
        } else {
            debug_assert!(false, "aliased read must be an IdentifierReference");
        }
    }
}

/// Whether a named class expression's inner binding is already initialized
/// when `init_node` executes. `extends`, decorators, and computed property
/// keys evaluate before the class binding leaves its TDZ; method bodies,
/// static blocks, and field initializers execute after initialization (unless
/// decorators can observe class members early).
fn class_expr_initialized_at(
    ast: &Ast<'_>,
    order: &TreeOrder,
    class_node: NodeId,
    init_node: NodeId,
) -> bool {
    let NodeKindData::Class(class) = ast.kind_data(class_node) else {
        return false;
    };
    if !class.decorators(ast).is_empty() {
        return false;
    }
    let init_pos = order.start(init_node);
    if init_pos == 0
        || !order
            .extent(class.body(ast).node_id())
            .contains_start(init_pos)
    {
        return false;
    }
    let mut in_body = false;
    for id in class.body(ast).body(ast).iter() {
        let element = ast.get_node_in_sub_range(id);
        match ast.class_element_data(element) {
            ClassElementData::MethodDefinition(method) => {
                if !method.decorators(ast).is_empty() {
                    return false;
                }
                if !in_body
                    && order
                        .extent(method.value(ast).node_id())
                        .contains_start(init_pos)
                {
                    in_body = true;
                }
            }
            ClassElementData::PropertyDefinition(prop) => {
                if !prop.decorators(ast).is_empty() {
                    return false;
                }
                if !in_body
                    && let Some(value) = prop.value(ast)
                    && expr_contains_ident(ast, value, init_node)
                {
                    in_body = true;
                }
            }
            ClassElementData::StaticBlock(block) => {
                if !in_body && order.extent(block.node_id()).contains_start(init_pos) {
                    in_body = true;
                }
            }
            ClassElementData::TsMethodDefinition(method) => {
                if !method.decorators(ast).is_empty() {
                    return false;
                }
            }
            ClassElementData::TsIndexSignature(_) => {}
        }
    }
    in_body
}

pub(in crate::compress) fn expr_contains_ident(ast: &Ast<'_>, expr: Expr, target: NodeId) -> bool {
    struct Finder<'a, 'b> {
        ast: &'b Ast<'a>,
        target: NodeId,
        found: bool,
    }
    impl<'a> Visit<'a> for Finder<'a, '_> {
        fn ast(&self) -> &Ast<'a> {
            self.ast
        }

        fn visit_expr(&mut self, node: Expr) {
            if !self.found {
                node.visit_children_with(self);
            }
        }

        fn visit_stmt(&mut self, node: Stmt) {
            if !self.found {
                node.visit_children_with(self);
            }
        }

        fn visit_identifier_reference(&mut self, node: IdentifierReference) {
            if node.node_id() == self.target {
                self.found = true;
            }
        }
    }
    let mut finder = Finder {
        ast,
        target,
        found: false,
    };
    expr.visit_with(&mut finder);
    finder.found
}

/// Whether `scope` is in a derived class constructor, or in an arrow
/// function nested in one, where reading `this` before `super()` throws.
/// `constructors` caches the constructor function of each derived class, so
/// that each class body is scanned once.
fn in_derived_constructor(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    mut scope: ScopeId,
    constructors: &mut FxHashMap<NodeId, Option<NodeId>>,
) -> bool {
    loop {
        let info = semantic.scope(scope);
        match info.kind {
            // An arrow function takes `this` from the enclosing function.
            ScopeKind::Function
                if ast.node_kind(info.node) != NodeKind::ArrowFunctionExpression =>
            {
                break;
            }
            // The heritage and computed keys of a nested class also take
            // `this` from the enclosing function.
            ScopeKind::Function | ScopeKind::Block | ScopeKind::FunctionBody | ScopeKind::Class => {
                let Some(parent) = info.parent else {
                    return false;
                };
                scope = parent;
            }
            _ => return false,
        }
    }
    let function = semantic.scope(scope).node;
    let Some(parent) = semantic.scope(scope).parent else {
        return false;
    };
    let NodeKindData::Class(class) = ast.kind_data(semantic.scope(parent).node) else {
        return false;
    };
    if class.super_class(ast).is_none() {
        return false;
    }
    let constructor = *constructors.entry(class.node_id()).or_insert_with(|| {
        class.body(ast).body(ast).iter().find_map(|id| {
            match ast.class_element_data(ast.get_node_in_sub_range(id)) {
                ClassElementData::MethodDefinition(method)
                    if method.kind(ast) == MethodDefinitionKind::Constructor =>
                {
                    Some(method.value(ast).node_id())
                }
                _ => None,
            }
        })
    });
    constructor == Some(function)
}

/// Whether `scope` reaches `declared` through blocks only, so that `this`
/// means the same value in both.
fn in_this_scope(semantic: &Semantic<'_>, mut scope: ScopeId, declared: ScopeId) -> bool {
    while scope != declared {
        let info = semantic.scope(scope);
        if info.kind != ScopeKind::Block {
            return false;
        }
        let Some(parent) = info.parent else {
            return false;
        };
        scope = parent;
    }
    true
}

fn collect_shorthand_values(ast: &Ast<'_>) -> IdSet<NodeId> {
    let mut values = IdSet::with_capacity(ast.node_count());
    for (index, &kind) in ast.node_kinds().raw.iter().enumerate() {
        if kind == NodeKind::ObjectProperty
            && let NodeKindData::ObjectProperty(property) = ast.kind_data(NodeId::from_usize(index))
            && property.shorthand(ast)
        {
            values.insert(property.value(ast).node_id());
        }
    }
    values
}

#[inline]
fn printed_name<'a>(
    ast: &'a Ast<'_>,
    semantic: &Semantic<'_>,
    renames: &Renames,
    symbol: SymbolId,
) -> Option<&'a str> {
    if let Some(slot) = renames.symbol_slot(symbol) {
        return Some(ast.get_utf8(renames.names[slot]));
    }
    ast.get_wtf8(semantic.symbol_name(symbol)).as_str()
}

#[inline]
fn target_printed_utf8(
    ast: &Ast<'_>,
    renames: &Renames,
    symbol: SymbolId,
    binding: NodeId,
) -> Option<AstUtf8> {
    if let Some(slot) = renames.symbol_slot(symbol) {
        return Some(renames.names[slot]);
    }
    match ast.kind_data(binding) {
        NodeKindData::BindingIdentifier(ident) => Some(ident.name(ast)),
        _ => None,
    }
}

#[inline]
fn is_banned_target_name(name: &str) -> bool {
    matches!(
        name,
        "arguments"
            | "__proto__"
            | "eval"
            | "await"
            | "yield"
            | "let"
            | "static"
            | "implements"
            | "interface"
            | "package"
            | "private"
            | "protected"
            | "public"
    )
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_ast::{Lang, SourceType};
    use swc_next_ecma_codegen::{Options as GeneratorOptions, generate};
    use swc_next_ecma_parser::{CommentMode, NoTokenParserConfig, Options, Parser};

    use crate::{CompressOptions, MangleOptions, Minifier, MinifierOptions};

    fn minify_with(source: &str, source_type: SourceType, options: &MinifierOptions) -> String {
        let run = |input: &str, opts: &MinifierOptions| {
            let allocator = Allocator::new();
            let parsed = Parser::init(
                &allocator,
                input,
                Options {
                    source_type,
                    lang: Lang::Js,
                    preserve_parens: false,
                    comments: CommentMode::Annotations,
                    ..Options::default()
                },
                NoTokenParserConfig,
            )
            .parse();
            let mut ast = parsed.ast;
            Minifier::minify(&mut ast, opts.clone());
            generate(
                &ast,
                GeneratorOptions {
                    minify: true,
                    comments: false,
                    ..GeneratorOptions::default()
                },
            )
            .code
        };
        let output = run(source, options);
        let repeat_options = MinifierOptions {
            mangle: None,
            ..options.clone()
        };
        assert_eq!(run(&output, &repeat_options), output);
        output
    }

    fn compress(source: &str) -> String {
        let options = MinifierOptions {
            compress: Some(CompressOptions::default()),
            mangle: None,
        };
        minify_with(source, SourceType::Script, &options)
    }

    fn compress_mangled(source: &str) -> String {
        let options = MinifierOptions {
            compress: Some(CompressOptions::default()),
            mangle: Some(MangleOptions::default()),
        };
        minify_with(source, SourceType::Script, &options)
    }

    fn compress_module(source: &str) -> String {
        let options = MinifierOptions {
            compress: Some(CompressOptions {
                top_level: true,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        minify_with(source, SourceType::Module, &options)
    }

    #[test]
    fn alias_elimination() {
        let out = compress(
            "function m(ctx){var a=ctx.i(1);function g(o){return(0,a.f)(o)}var b=a;function h(o){return(0,b.f)(o)}return[g,h]}",
        );
        assert_eq!(
            out,
            "function m(ctx){var a=ctx.i(1);return[function(o){return(0,a.f)(o)},function(o){return(0,a.f)(o)}]}"
        );

        let out = compress_mangled(
            "function m(ctx){var a=ctx.i(1);function g(o){return(0,a.f)(o)}var b=a;function h(o){return(0,b.f)(o)}return[g,h]}",
        );
        assert!(!out.contains(",r=") && !out.contains(",n=") && out.matches(".f)(").count() == 2);

        let out = compress(
            "function m(ctx){function walk(x){return x?walk(x.next):x}const exported=walk;ctx.s([\"walk\",exported])}",
        );
        assert_eq!(
            out,
            "function m(ctx){ctx.s([\"walk\",function walk(x){return x&&walk(x.next)}])}"
        );

        let out = compress_mangled(
            "function m(ctx){function walk(x){return x?walk(x.next):x}const exported=walk;ctx.s([\"walk\",exported])}",
        );
        assert!(!out.contains("let ") && !out.contains("const ") && !out.contains("var "));

        let out = compress("function f(ctx){var a=ctx.i(1);var b=a;var c=b;return[b,c]}");
        assert_eq!(out, "function f(ctx){var a=ctx.i(1);return[a,a]}");

        let out = compress("function f(ctx){var a=ctx.i(1);var b=a;var c=b;return[a,c]}");
        assert_eq!(out, "function f(ctx){var a=ctx.i(1);return[a,a]}");

        let out = compress("function f(){var a=g();var b=a;return[b,b]}");
        assert_eq!(out, "function f(){var a=g();return[a,a]}");

        let out = compress("function f(x){return(function(a){var b=a;return[b,b]})(x)}");
        assert_eq!(out, "function f(x){return[x,x]}");

        let out = compress("function f(g){return(function(a){var b=a;return[b,b]})(g())}");
        assert_eq!(out, "function f(g){return(a=>[a,a])(g())}");

        let es2021 = MinifierOptions {
            compress: Some(CompressOptions {
                target: 2021,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let out = minify_with(
            "function f(o){var a=o();var b=a;a.p&&(b.p=1)}",
            SourceType::Script,
            &es2021,
        );
        assert_eq!(out, "function f(o){o().p&&=1}");

        let out = compress("function f(o){var a=o();var b=a;return typeof b===\"undefined\"}");
        assert_eq!(out, "function f(o){return\"u\"<typeof o()}");

        let out = compress("function f(){return class C{m(){let b=C;return[b,b]}}}");
        assert_eq!(out, "function f(){return class C{m(){return[C,C]}}}");

        let out = compress("function f(){return class C{static{let b=C;use(b,b)}}}");
        assert_eq!(out, "function f(){return class C{static{use(C,C)}}}");

        let out = compress("function f(){return class C{p=(()=>{let b=C;return[b,b]})()}}");
        assert_eq!(out, "function f(){return class C{p=[C,C]}}");

        let out = compress("function f(g){let a=g();if(false)a=0;const b=a,c=a;return[a,b,c]}");
        assert_eq!(out, "function f(g){let a=g();return[a,a,a]}");
    }

    #[test]
    fn alias_soundness_guards() {
        let out = compress(
            "function m(ctx){var a=ctx.i(1);var b=a;return[function(x){a=x},function(){return b}]}",
        );
        assert!(out.contains("b=a") && out.contains("return b"));

        let out = compress("function m(ctx){var a=ctx.i(1);var b=a;b=ctx.i(2);return[a,b]}");
        assert!(out.contains("b=a") && out.contains("b=ctx.i(2)"));

        let out = compress(
            "function m(ctx){var a=ctx.i(1);function g(){return b}var x=g();var y=g();var b=a;return[x,y,b]}",
        );
        assert!(out.contains("b=a") && out.contains("return b"));

        let out = compress("function m(){var b=a;var a=g();return[a,b]}");
        assert!(out.contains("b=a") && out.contains("[a,b]"));

        let out = compress("function m(f){var eval=f();var b=eval;return[eval,b(\"x\"),b(\"y\")]}");
        assert!(out.contains("b=eval") && out.contains("b(\"x\")"));

        let out = compress(
            "function m(f){var await=f();var b=await;return[await,async function(){return b}]}",
        );
        assert!(out.contains("b=await") && out.contains("return b"));

        let out = compress(
            "function m(f){var yield=f();var b=yield;return[yield,function*(){return b}]}",
        );
        assert!(out.contains("b=yield") && out.contains("return b"));

        let out = compress_module("import{a}from\"./x\";function m(){const b=a;return[b,b]}m();");
        assert!(out.contains("b=a") && out.contains("[b,b]"));

        let out = compress("function f(a){var b=a;arguments[0]=42;return[b,b]}");
        assert!(out.contains("b=a") && out.contains("[b,b]"));

        let out = compress(
            "function f(fns){for(let i=0;i<2;i++){var a=make(i);const b=a;fns.push(a,()=>b)}}",
        );
        assert!(out.contains("let b=a") && out.contains("=>b"));

        let out = compress(
            "function make(){let saved;const X=class C{[(()=>{let b=C;saved=()=>b;return\"x\"})()](){}};return saved}",
        );
        assert!(out.contains("b=C") && out.contains("=>b"));

        let out = compress(
            "function make(){let saved;const X=class C{[(()=>{let b=C;saved=()=>b;return\"x\"})()]=1};return saved}",
        );
        assert!(out.contains("b=C") && out.contains("=>b"));

        let out = compress(
            "function make(){let saved;const X=class C extends(()=>{let b=C;saved=()=>b;return Object})(){};return saved}",
        );
        assert!(out.contains("b=C") && out.contains("=>b"));

        let out = compress("function f(g){let a=g();const b=a,c=a;a=g();return[b,b,c,c,a]}");
        assert!(out.contains("b=a") && out.contains("c=a") && out.contains("[b,b,c,c,"));
    }

    #[test]
    fn alias_shadowing_and_mangling() {
        let out = compress(
            "function m(ctx){var a=ctx.i(1);var b=a;function h(a){return(0,b.f)(a)}return[a,h]}",
        );
        assert!(out.contains("b=a") && out.contains("b.f"));

        let out = compress_mangled(
            "function m(ctx){var a=ctx.i(1);function g(o){return(0,a.f)(o)}var b=a;function h(o,p){return(0,b.f)(o,p)}return[g,h]}",
        );
        let decl_end = out.find(';').unwrap();
        assert!(!out[..decl_end].contains(','));
        let h_start = out.rfind("function(").unwrap();
        let h_body = &out[h_start..];
        let p1 = h_body.as_bytes()[9] as char;
        let p2 = h_body.as_bytes()[11] as char;
        let recv_idx = h_body.find(".f)(").unwrap() - 1;
        let recv = h_body.as_bytes()[recv_idx] as char;
        assert_ne!(recv, p1);
        assert_ne!(recv, p2);

        let out = compress(
            "function m(ctx){var a=ctx.i(1);var b=a;function h(){return b}use(a);{let a=ctx.i(2);use(a);return[a,h]}}",
        );
        assert!(out.contains("b=a") && out.contains("return b"));

        // A moved recursive function keeps its name, which binds inside it.
        let out = compress(
            "function m(ctx){var x=ctx.i(1);var b=x;function g(){function x(n){return n>0?x(n-1)+b.f:0}return x(ctx.k)}return[x,g]}",
        );
        assert!(out.contains("b=x") && out.contains("b.f"));
    }

    #[test]
    fn alias_shorthand_and_size() {
        let out = compress("function f(g){var a=g();var longAlias=a;return[a,{longAlias}]}");
        assert_eq!(out, "function f(g){var a=g();return[a,{longAlias:a}]}");

        let out = compress("function f(g){var a=g();var longAlias=a;return{longAlias}}");
        assert_eq!(out, "function f(g){return{longAlias:g()}}");

        let out = compress(
            "function f(g){var longTarget=g();var longAlias=longTarget;return[longTarget,{longAlias},{longAlias},{longAlias}]}",
        );
        assert!(out.contains("longAlias=longTarget") && out.contains("{longAlias}"));

        let out = compress(
            "function f(g){var veryLongTargetName=g();var b=veryLongTargetName;return[veryLongTargetName,b,b,b,b,b]}",
        );
        assert!(
            out.contains("b=veryLongTargetName") && out.contains("[veryLongTargetName,b,b,b,b,b]")
        );
    }

    #[test]
    fn this_aliases() {
        let out = compress("function f(){var self=this;self.a();self.b(self.c)}");
        assert_eq!(out, "function f(){this.a(),this.b(this.c)}");

        let out = compress_mangled("function f(){var self=this;self.a();self.b()}");
        assert_eq!(out, "function f(){this.a(),this.b()}");

        let out =
            compress_mangled("function f(){var self=this;self.a();self.b();self.c();self.d()}");
        assert_eq!(out, "function f(){var a=this;a.a(),a.b(),a.c(),a.d()}");

        let out = compress("function f(x){var self=this;if(x){self.a=1}return self}");
        assert_eq!(out, "function f(x){return x&&(this.a=1),this}");

        let out = compress("function f(){var self=this;return{self}}");
        assert_eq!(out, "function f(){return{self:this}}");

        let out = compress("function f(){return function(){var self=this;return self}()}");
        assert_eq!(out, "function f(){return function(){return this}()}");

        let out = compress("function f(){var self=this;g(function(){self.a()});return self}");
        assert_eq!(
            out,
            "function f(){var self=this;return g(function(){self.a()}),self}"
        );

        let out = compress("function f(){var self=this;g(()=>self.a());return self}");
        assert_eq!(
            out,
            "function f(){var self=this;return g(()=>self.a()),self}"
        );

        let out = compress("function f(){self.a();var self=this;return self}");
        assert_eq!(out, "function f(){self.a();var self=this;return self}");

        let out = compress("function f(){var self=this;with(o)self.a()}");
        assert_eq!(out, "function f(){var self=this;with(o)self.a()}");

        let out = compress("function f(){var self=this;return[delete self,self.a]}");
        assert_eq!(
            out,
            "function f(){var self=this;return[delete self,self.a]}"
        );

        let out = compress("function f(){var self=this;var x=self;return x}");
        assert_eq!(out, "function f(){return this}");

        let out = compress("function f(){var self=this,me=self;me.a();me.b()}");
        assert_eq!(out, "function f(){this.a(),this.b()}");

        let out = compress("function f(){var self=this;var me=self;me.a();self.b()}");
        assert_eq!(out, "function f(){this.a(),this.b()}");

        let out =
            compress("function f(){var self=this;var me=self;return function(){return me.a}}");
        assert_eq!(
            out,
            "function f(){var self=this;return function(){return self.a}}"
        );

        let out = compress("class B extends A{constructor(){var self=this;super();self.x=1}}");
        assert_eq!(
            out,
            "class B extends A{constructor(){var self=this;super(),self.x=1}}"
        );

        let out =
            compress("class B extends A{constructor(){(()=>{var self=this;super();self.x=1})()}}");
        assert_eq!(
            out,
            "class B extends A{constructor(){(()=>{var self=this;super(),self.x=1})()}}"
        );

        let out = compress(
            "class B extends A{constructor(){class C{[(()=>{var self=this;super();return self.x})()](){}}g(C)}}",
        );
        assert_eq!(
            out,
            "class B extends A{constructor(){class C{[(()=>{var self=this;return super(),self.x})()](){}}g(C)}}"
        );

        let out = compress("function f(){var self=this;function g(s){return s.x}return g(self)}");
        assert_eq!(out, "function f(){return this.x}");
    }
}
