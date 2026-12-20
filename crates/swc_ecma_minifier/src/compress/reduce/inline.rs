//! Constant binding inlining (`reduce_vars`) during reduction.
//!
//! Tracks never-reassigned local bindings with constant initializers and
//! plans profitable substitutions at their reads.
//!
//! ```js
//! // Before
//! function f(x) {
//!   const offset = 1;
//!   return x + offset;
//! }
//!
//! // After
//! function f(x) {
//!   return x + 1;
//! }
//! ```

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Ast, Expr, ExprData, Function, FunctionType, NodeId, NodeKind, NodeKindData, ScopeId, SymbolId,
    VariableDeclarator, VariableKind,
};
use swc_next_ecma_semantic::{Declaration, ReferenceId, Semantic, SymbolFlags};

use super::{
    Constant, Context, Declarations, Declarator, Reduction, cost,
    declarations::{
        DECL_EMPTY, DECL_INDEX_MASK, DECL_OVERFLOW, DECL_TAG_DECLARATOR, DECL_TAG_FUNCTION,
    },
    eval::Eval,
    unused::{Container, UnusedState},
};
use crate::{
    compress::{
        order::Extent,
        value::{Value, skip_parentheses},
    },
    id_set::IdSet,
};

/// A binding declared once, with an initializer that runs before every
/// statement that follows it.
#[derive(Clone, Copy)]
pub(super) struct InlineCandidate {
    /// The `var` declaration that holds the declarator, which must be in
    /// `Declarations::top_level` unless `within` is set.
    holder: Option<NodeId>,
    /// The block that holds a `var` declaration outside
    /// `Declarations::top_level`, whose reads must all be in the block.
    within: Option<NodeId>,
    declarator: VariableDeclarator,
    extent: Extent,
    pub(super) symbol: SymbolId,
    binding: NodeId,
    scope: ScopeId,
    init: Expr,
    /// Whether the declaration stays, because other code can see it.
    keep: bool,
}

/// Inline candidates with a non-read-only use, kept off the hot path until
/// all their non-read-only uses are removed.
#[derive(Default)]
pub(super) struct DormantWrittenInline {
    pub(super) candidates: Vec<InlineCandidate>,
    pub(super) symbols: IdSet<SymbolId>,
    pub(super) promoted: Vec<SymbolId>,
    pub(super) dropped: Vec<InlineCandidate>,
}

impl Reduction {
    /// Use the normal dominance and size checks for local flags and other
    /// simple scalar literals before selecting names for function moves.
    pub(super) fn inline_literals(
        &mut self,
        ast: &mut Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let semantic = context.semantic;
        for &(symbol, binding, declarator) in &declarations.declarator_list {
            let Some(init) = declarator.init else {
                continue;
            };
            if !matches!(
                ast.node_kind(init.node_id()),
                NodeKind::BooleanLiteral | NodeKind::NumericLiteral | NodeKind::NullLiteral
            ) || declarator.in_loop_head
                || !context.in_function.contains(symbol)
                || context.not_read_only.contains(symbol)
                || semantic.declaration_ids(symbol).len() != 1
            {
                continue;
            }
            let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
            if declaration.node == binding {
                self.try_push_inline_candidate(
                    ast,
                    context,
                    declarations,
                    symbol,
                    declaration,
                    declarator,
                );
            }
        }
        self.inline_scalars(ast, context, declarations);
    }

    /// Collects the bindings declared once by a declarator that runs before
    /// every statement that follows it.
    pub(super) fn collect_inline_candidates(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let semantic = context.semantic;
        let symbol_decls = &declarations.symbol_decls;
        for symbol in context.in_function.iter() {
            let raw = symbol_decls
                .get(symbol.index())
                .copied()
                .unwrap_or(DECL_EMPTY);
            if raw < DECL_TAG_DECLARATOR
                || (raw >= DECL_TAG_FUNCTION && raw != DECL_OVERFLOW)
                || semantic.uses(symbol).is_empty()
            {
                continue;
            }
            let flags = semantic.symbol_flags(symbol);
            if !flags.intersects(
                SymbolFlags::FUNCTION_SCOPED_VAR
                    | SymbolFlags::BLOCK_SCOPED_VAR
                    | SymbolFlags::CONST_VAR,
            ) || flags.intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
                || semantic.declaration_ids(symbol).len() != 1
            {
                continue;
            }
            let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
            let declarator = if raw != DECL_OVERFLOW {
                let (_, binding, decl) =
                    declarations.declarator_list[(raw & DECL_INDEX_MASK) as usize];
                if binding != declaration.node || decl.in_loop_head {
                    continue;
                }
                decl
            } else {
                let Some(declarator) = declarations.statement(symbol, declaration.node) else {
                    continue;
                };
                declarator
            };
            self.try_push_inline_candidate(
                ast,
                context,
                declarations,
                symbol,
                declaration,
                declarator,
            );
        }
        self.collect_exposed_const_candidates(ast, context, declarations);
        self.finish_inline_candidates(ast, context, declarations);
    }

    /// Collects the `const` bindings that other code can see. Their reads
    /// take a constant value, and their declarations stay.
    pub(super) fn collect_exposed_const_candidates(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let semantic = context.semantic;
        for &symbol in context.exposed_consts {
            // An assignment to a `const` throws, and must stay.
            if context.not_read_only.contains(symbol) {
                continue;
            }
            let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
            let Some(declarator) = declarations.statement(symbol, declaration.node) else {
                continue;
            };
            let Some(init) = declarator.init else {
                continue;
            };
            // A value in place of `__proto__` in `{ __proto__ }` sets the
            // prototype.
            if declarator.kind != VariableKind::Const
                || ast.get_wtf8(semantic.symbol_name(symbol)).as_bytes() == b"__proto__"
                || ast.node_kind(semantic.scope(declaration.scope).node)
                    == NodeKind::SwitchStatement
                || !self.may_become_constant_init(ast, context, declarations, init)
            {
                continue;
            }
            self.inline_candidate_symbols.insert(symbol);
            self.inline_candidates.push(InlineCandidate {
                holder: None,
                within: None,
                declarator: declarator.node,
                extent: declarator.extent,
                symbol,
                binding: declaration.node,
                scope: declaration.scope,
                init,
                keep: true,
            });
        }
    }

    pub(super) fn try_push_inline_candidate(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
        declaration: Declaration,
        declarator: Declarator,
    ) {
        let Some(init) = declarator.init else {
            return;
        };
        // Reject initializers that can never become either a scalar constant or
        // a constant record before touching `Semantic`, string tables, or
        // `declarations.joinable`.
        let unwrapped = skip_parentheses(ast, init);
        match ast.expr_data(unwrapped) {
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::IdentifierReference(_)
            | ExprData::UnaryExpression(_)
            | ExprData::BinaryExpression(_)
            | ExprData::LogicalExpression(_)
            | ExprData::ConditionalExpression(_)
            | ExprData::SequenceExpression(_)
            | ExprData::CallExpression(_)
            | ExprData::ChainExpression(_)
            | ExprData::TemplateLiteral(_)
            | ExprData::ObjectExpression(_) => {}
            ExprData::MemberExpression(_) => {
                if !self.has_record_candidates
                    && !self.has_inlined_members
                    && !self.global_members.contains(unwrapped.node_id())
                {
                    return;
                }
            }
            _ => return,
        }
        let semantic = context.semantic;
        let name = semantic.symbol_name(symbol);
        // `arguments` can also name the arguments object, and a value
        // in place of `__proto__` in `{ __proto__ }` sets the prototype.
        if semantic.uses(symbol).is_empty()
            || matches!(ast.get_wtf8(name).as_bytes(), b"arguments" | b"__proto__")
        {
            return;
        }
        // A `var` declaration can join the top level when a branch is
        // decided.
        let holder = declarator.holder.node_id();
        let within = var_block(declarations, declarator);
        let (dominates, var_holder) = match declarator.kind {
            VariableKind::Var => (declarations.joinable(holder), Some(holder)),
            // A `case` can jump past the declaration.
            VariableKind::Let | VariableKind::Const => {
                let scope = semantic.scope(declaration.scope);
                (
                    ast.node_kind(scope.node) != NodeKind::SwitchStatement
                        && !declarations.blocks_function(ast, name),
                    None,
                )
            }
            _ => (false, None),
        };
        // A scalar can also be inlined from a `var` in a block, when its
        // reads are in the block; see `inline_scalars`.
        if let ExprData::ObjectExpression(object) = ast.expr_data(unwrapped) {
            if dominates {
                self.try_push_record_candidate(
                    ast,
                    context,
                    declarations,
                    var_holder,
                    symbol,
                    declaration,
                    declarator,
                    object,
                );
            }
        } else if (dominates || within.is_some())
            && self.may_become_constant_init(ast, context, declarations, unwrapped)
        {
            let candidate = InlineCandidate {
                holder: var_holder,
                within,
                declarator: declarator.node,
                extent: declarator.extent,
                symbol,
                binding: declaration.node,
                scope: declaration.scope,
                init,
                keep: false,
            };
            if context.not_read_only.contains(symbol) {
                let dormant = self.dormant_written.get_or_insert_default();
                dormant.symbols.insert(symbol);
                dormant.candidates.push(candidate);
            } else {
                self.inline_candidate_symbols.insert(symbol);
                self.inline_candidates.push(candidate);
            }
        }
    }

    #[cold]
    #[inline(never)]
    pub(super) fn maybe_queue_written_promotion(
        &mut self,
        semantic: &Semantic<'_>,
        symbol: SymbolId,
    ) {
        let Some(dormant) = self.dormant_written.as_deref_mut() else {
            return;
        };
        if !dormant.symbols.contains(symbol) {
            return;
        }
        if semantic.uses(symbol).iter().all(|&use_id| {
            self.removed_references.contains(use_id)
                || semantic.reference(use_id).flags.is_read_only()
        }) {
            dormant.symbols.remove(symbol);
            dormant.promoted.push(symbol);
        }
    }

    /// Promotes dormant written inline candidates whose non-read-only uses have
    /// all been removed, restoring any active candidates dropped by `Eval::Never`
    /// and scheduling branch rechecks in the promoted candidates' scopes.
    #[cold]
    #[inline(never)]
    pub(super) fn promote_written_candidates(&mut self, context: &Context<'_, '_>) {
        let Some(mut dormant) = self.dormant_written.take() else {
            return;
        };
        let promoted = std::mem::take(&mut dormant.promoted);
        let semantic = context.semantic;
        let dead_code = context.options.dead_code;
        let need_recheck = dead_code && self.decided_with.is_some();
        let mut promoted_set = IdSet::default();
        for &symbol in &promoted {
            promoted_set.insert(symbol);
        }
        let mut moved_any = false;
        let mut write = 0;
        for read in 0..dormant.candidates.len() {
            let candidate = dormant.candidates[read];
            if promoted_set.contains(candidate.symbol) {
                moved_any = true;
                self.inline_candidates.push(candidate);
                self.inline_candidate_symbols.insert(candidate.symbol);
                if dead_code {
                    let symbol = candidate.symbol;
                    for &use_id in semantic.uses(symbol) {
                        let reference = semantic.reference(use_id);
                        if reference.symbol == Some(symbol) {
                            self.inline_candidate_reads.insert(reference.node);
                        }
                    }
                    if need_recheck {
                        let scope_node = semantic.scope(candidate.scope).node;
                        let scope_extent = context.order.extent(scope_node);
                        let extent = if scope_extent.start != 0 {
                            scope_extent
                        } else {
                            Extent {
                                start: 0,
                                end: u32::MAX,
                            }
                        };
                        if self.recheck_extents.last() != Some(&extent) {
                            self.recheck_extents.push(extent);
                        }
                    }
                }
            } else {
                dormant.candidates[write] = candidate;
                write += 1;
            }
        }
        dormant.candidates.truncate(write);
        if moved_any {
            if !dormant.dropped.is_empty() {
                self.inline_candidates.append(&mut dormant.dropped);
            }
            self.inline_candidates
                .sort_unstable_by_key(|candidate| candidate.extent.start);
            self.has_inline_candidates = !self.inline_candidates.is_empty();
            self.compared_reads_computed = false;
            self.compared_reads.clear();
            self.unblock_record_candidates();
        }
        if !dormant.candidates.is_empty() {
            self.dormant_written = Some(dormant);
        }
    }

    pub(super) fn finish_inline_candidates(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        if !self.record_candidates.is_empty() {
            self.finish_record_candidates(ast, context, declarations);
        }
        // An initializer can read a binding inlined before it.
        self.inline_candidates
            .sort_unstable_by_key(|candidate| candidate.extent.start);
        self.has_inline_candidates = !self.inline_candidates.is_empty();
        if context.options.dead_code && self.has_inline_candidates {
            let semantic = context.semantic;
            if self.inline_candidates.len() >= 16 && ast.node_count() >= 512 {
                self.inline_candidate_reads.grow_to(ast.node_count());
            }
            for candidate in &self.inline_candidates {
                let symbol = candidate.symbol;
                for &use_id in semantic.uses(symbol) {
                    let reference = semantic.reference(use_id);
                    if reference.symbol == Some(symbol) {
                        self.inline_candidate_reads.insert(reference.node);
                    }
                }
            }
        }
    }

    /// Re-collects dropped inline candidates inside `recheck_extents` after
    /// `apply_undefined` inlines unpassed IIFE or moved-function parameters.
    #[cold]
    #[inline(never)]
    pub(super) fn recollect_inline_candidates_in_extents(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let semantic = context.semantic;
        let mut present = IdSet::default();
        for candidate in &self.inline_candidates {
            present.insert(candidate.symbol);
        }
        if let Some(dormant) = self.dormant_written.as_deref() {
            for candidate in &dormant.candidates {
                present.insert(candidate.symbol);
            }
        }
        let mut added = false;
        let mut restored = IdSet::default();
        for &(symbol, binding, declarator) in &declarations.declarator_list {
            if declarator.in_loop_head
                || declarator.init.is_none()
                || !self
                    .recheck_extents
                    .iter()
                    .any(|extent| extent.contains_start(declarator.extent.start))
            {
                continue;
            }
            if present.contains(symbol)
                || self.removed_symbols.contains(symbol)
                || self.inlined_symbols.contains(symbol)
                || self.record_candidate_symbols.contains(symbol)
                || !context.in_function.contains(symbol)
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
            let mut iter = semantic.declarations(symbol);
            let (Some(declaration), None) = (iter.next(), iter.next()) else {
                continue;
            };
            if declaration.node != binding {
                continue;
            }
            let Some(init) = declarator.init else {
                continue;
            };
            let name = semantic.symbol_name(symbol);
            if semantic.uses(symbol).is_empty()
                || matches!(ast.get_wtf8(name).as_bytes(), b"arguments" | b"__proto__")
            {
                continue;
            }
            let has_live_write = context.not_read_only.contains(symbol)
                && !semantic.uses(symbol).iter().all(|&use_id| {
                    self.removed_references.contains(use_id)
                        || semantic.reference(use_id).flags.is_read_only()
                });
            let holder = declarator.holder.node_id();
            let within = var_block(declarations, declarator);
            let (dominates, var_holder) = match declarator.kind {
                VariableKind::Var => (declarations.joinable(holder), Some(holder)),
                VariableKind::Let | VariableKind::Const => {
                    let scope = semantic.scope(declaration.scope);
                    (
                        ast.node_kind(scope.node) != NodeKind::SwitchStatement
                            && !declarations.blocks_function(ast, name),
                        None,
                    )
                }
                _ => (false, None),
            };
            if !(dominates || within.is_some())
                || !self.may_become_constant_init(ast, context, declarations, init)
            {
                continue;
            }
            let candidate = InlineCandidate {
                holder: var_holder,
                within,
                declarator: declarator.node,
                extent: declarator.extent,
                symbol,
                binding: declaration.node,
                scope: declaration.scope,
                init,
                keep: false,
            };
            if has_live_write {
                let dormant = self.dormant_written.get_or_insert_default();
                dormant.symbols.insert(symbol);
                dormant.candidates.push(candidate);
                continue;
            }
            self.inline_candidate_symbols.insert(symbol);
            self.inline_candidates.push(candidate);
            if context.options.dead_code {
                for &use_id in semantic.uses(symbol) {
                    let reference = semantic.reference(use_id);
                    if reference.symbol == Some(symbol) {
                        self.inline_candidate_reads.insert(reference.node);
                    }
                }
            }
            restored.insert(symbol);
            added = true;
        }
        if added {
            if let Some(dormant) = self.dormant_written.as_deref_mut()
                && !dormant.dropped.is_empty()
            {
                dormant.dropped.retain(|c| !restored.contains(c.symbol));
            }
            self.inline_candidates
                .sort_unstable_by_key(|candidate| candidate.extent.start);
            self.has_inline_candidates = true;
            self.compared_reads_computed = false;
            self.compared_reads.clear();
        }
    }

    /// Lazily finds equality comparisons between remaining inline candidates
    /// and constant expressions.
    fn collect_compared_reads<'a>(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        remaining: impl Iterator<Item = &'a InlineCandidate>,
    ) {
        self.compared_reads_computed = true;
        if declarations.eq_binaries.is_empty() {
            return;
        }
        let semantic = context.semantic;
        let mut candidate_reads = IdSet::default();
        let mut any_reads = false;
        for candidate in remaining {
            let symbol = candidate.symbol;
            if self.removed_symbols.contains(symbol) || self.inlined_symbols.contains(symbol) {
                continue;
            }
            for &use_id in semantic.uses(symbol) {
                if self.is_removed(use_id) {
                    continue;
                }
                let reference = semantic.reference(use_id);
                if reference.symbol == Some(symbol) {
                    candidate_reads.insert(reference.node);
                    any_reads = true;
                }
            }
        }
        if !any_reads {
            return;
        }
        for &binary in &declarations.eq_binaries {
            let left_raw = binary.left(ast);
            let right_raw = binary.right(ast);
            let left_id = left_raw.node_id();
            let right_id = right_raw.node_id();
            let left_may = candidate_reads.contains(left_id)
                || ast.node_kind(left_id) == NodeKind::ParenthesizedExpression;
            let right_may = candidate_reads.contains(right_id)
                || ast.node_kind(right_id) == NodeKind::ParenthesizedExpression;
            if !left_may && !right_may {
                continue;
            }
            let operator = binary.operator(ast);
            let (left, right) = (
                skip_parentheses(ast, left_raw),
                skip_parentheses(ast, right_raw),
            );
            for (read, other) in [(left, right), (right, left)] {
                let read_id = read.node_id();
                if candidate_reads.contains(read_id)
                    && self.constant(ast, context, declarations, other).is_some()
                {
                    self.compared_reads.insert(read_id, (operator, other));
                }
            }
        }
    }

    /// Inlines bindings that hold a constant for every read outside removed
    /// code, and propagates properties from non-escaping constant records.
    /// Returns whether anything was inlined.
    pub(super) fn inline(
        &mut self,
        ast: &mut Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) -> bool {
        self.inline_ran = true;
        if self.record_candidates.is_empty() {
            return self.inline_scalars(ast, context, declarations);
        }
        let mut changed = false;
        loop {
            let mut round = false;
            if !self.inline_candidates.is_empty() {
                round |= self.inline_scalars(ast, context, declarations);
            }
            if !self.record_candidates.is_empty() {
                round |= self.inline_records(ast, context, declarations);
            }
            if !round {
                break;
            }
            changed = true;
        }
        changed
    }

    fn inline_scalars(
        &mut self,
        ast: &mut Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) -> bool {
        if self.inline_candidates.is_empty() {
            return false;
        }
        let semantic = context.semantic;
        let mut changed = false;
        let mut uses = Vec::new();
        let mut candidates = std::mem::take(&mut self.inline_candidates);
        let has_dormant = self.dormant_written.is_some();
        let dead_code = context.options.dead_code;
        let mut write = 0;
        for read in 0..candidates.len() {
            let candidate = candidates[read];
            let InlineCandidate {
                holder,
                within,
                declarator,
                extent,
                symbol,
                binding,
                scope,
                init,
                keep,
            } = candidate;
            if self.removed_symbols.contains(symbol) || self.inlined_symbols.contains(symbol) {
                continue;
            }
            // A `var` in a block outside the top level is read only in the
            // block; see `var_block`.
            let outside = holder.is_some_and(|holder| !declarations.top_level.contains(holder));
            let within = within.filter(|_| outside);
            if outside && within.is_none() {
                candidates[write] = candidate;
                write += 1;
                continue;
            }
            // A read outside the block keeps the candidate pending, without
            // evaluating its initializer; see `var_block`.
            if let Some(block) = within {
                let block = context.order.extent(block);
                if !self.live_uses(semantic, symbol).all(|id| {
                    block.contains_start(context.order.start(semantic.reference(id).node))
                }) {
                    candidates[write] = candidate;
                    write += 1;
                    continue;
                }
            }
            // Cheap checks first: most initializers are not constant.
            // When `dead_code` is enabled, `inline_candidate_reads` avoids
            // touching `Semantic` per identifier; any candidate depending on an
            // unpassed IIFE/moved parameter is re-collected via `recheck_extents`
            // if `apply_undefined` actually inlines one.
            let eval_result = if dead_code {
                self.eval::<true, false, false>(ast, context, declarations, init)
            } else {
                self.eval::<true, true, false>(ast, context, declarations, init)
            };
            let value = match eval_result {
                Eval::Constant(value) => value,
                Eval::Pending => {
                    candidates[write] = candidate;
                    write += 1;
                    continue;
                }
                Eval::Never => {
                    if has_dormant && let Some(dormant) = self.dormant_written.as_deref_mut() {
                        dormant.dropped.push(candidate);
                    }
                    continue;
                }
            };
            let Some(cost) = cost(value, context.options.booleans) else {
                continue;
            };
            let live: &[ReferenceId] = if keep {
                // An export specifier names the binding and keeps it.
                uses.clear();
                uses.extend(self.live_uses(semantic, symbol).filter(|&id| {
                    ast.node_kind(semantic.reference(id).node) == NodeKind::IdentifierReference
                }));
                &uses
            } else if self.removed_count == 0 {
                semantic.uses(symbol)
            } else {
                uses.clear();
                uses.extend(self.live_uses(semantic, symbol));
                &uses
            };
            if live.is_empty() {
                continue;
            }
            // A JSX element name such as `<Tag />` cannot take a value, and
            // needs the declaration.
            if !keep
                && live.iter().any(|&id| {
                    ast.node_kind(semantic.reference(id).node) != NodeKind::IdentifierReference
                })
            {
                candidates[write] = candidate;
                write += 1;
                continue;
            }
            debug_assert!(
                live.iter()
                    .all(|&id| semantic.reference(id).flags.is_read_only())
            );
            let name = (context.name_length)(ast, binding);
            // The declarator `a=value,` is removed, unless it stays.
            let limit = if keep {
                live.len() * name
            } else {
                live.len() * name + name + cost + 2
            };
            if live.len().saturating_mul(cost) > limit {
                if !context.options.evaluate
                    || !reads_follow(
                        ast,
                        context,
                        self.moved.targets_lookup(),
                        &self.removed_references,
                        live,
                        symbol,
                        scope,
                        extent,
                    )
                {
                    candidates[write] = candidate;
                    write += 1;
                    continue;
                }
                if !self.compared_reads_computed {
                    self.collect_compared_reads(
                        ast,
                        context,
                        declarations,
                        candidates[..write].iter().chain(&candidates[read..]),
                    );
                }
                if self.compared_reads.is_empty() {
                    candidates[write] = candidate;
                    write += 1;
                    continue;
                }
                // A comparison with a constant that folds costs nothing.
                let printed = live
                    .iter()
                    .filter(|id| {
                        !self
                            .compared_reads
                            .get(&semantic.reference(**id).node)
                            .is_some_and(|&(operator, other)| {
                                self.constant(ast, context, declarations, other)
                                    .is_some_and(|other| {
                                        Value::binary(ast, operator, value, other).is_some()
                                    })
                            })
                    })
                    .count();
                if printed * cost > limit {
                    candidates[write] = candidate;
                    write += 1;
                    continue;
                }
            } else if !reads_follow(
                ast,
                context,
                self.moved.targets_lookup(),
                &self.removed_references,
                live,
                symbol,
                scope,
                extent,
            ) {
                candidates[write] = candidate;
                write += 1;
                continue;
            }
            let constant = match value {
                Value::Undefined => Constant::Undefined,
                Value::Null => Constant::Null,
                Value::Boolean(value) => Constant::Boolean(value),
                Value::Number(value) => Constant::Number(value),
                Value::String(value) => Constant::String(ast.add_wtf8(value)),
                Value::BigInt => continue,
            };
            self.inlined_symbols.insert(symbol);
            changed = true;
            for &id in live {
                let node = semantic.reference(id).node;
                self.inlined.insert(node, constant);
                if self.inlined_set.insert(node) {
                    self.inlined_order.push(node);
                }
            }
            if keep {
                continue;
            }
            self.removed.insert(binding);
            self.constant_bindings.insert(binding);
            if let Some(state) = self.unused_states.get_mut(symbol.index()) {
                *state = UnusedState::None;
            }
            // The reads and writes in the removed declarator are removed.
            let mut ready = std::mem::take(&mut self.ready);
            self.remove_references(ast, context, Container::Declarator(declarator), &mut ready);
            self.ready = ready;
        }
        candidates.truncate(write);
        self.has_inline_candidates = !candidates.is_empty();
        self.inline_candidates = candidates;
        changed
    }
}

/// The block that directly holds the `var` declaration of `declarator`
/// outside `Declarations::top_level`.
///
/// The statements of a block run in order, and a jump only leaves the block
/// or goes back to its start, so a read in the block that follows the
/// declarator runs after it, also in a loop. A read elsewhere can run when
/// the block does not, and sees `undefined`.
fn var_block(declarations: &Declarations, declarator: Declarator) -> Option<NodeId> {
    if declarator.kind != VariableKind::Var {
        return None;
    }
    let holder = declarator.holder.node_id();
    if declarations.top_level.contains(holder) {
        return None;
    }
    declarations.var_blocks.get(&holder).copied()
}

const MAX_VISITED_FUNCTIONS: usize = 16;

struct VisitedFunctions {
    symbols: [SymbolId; MAX_VISITED_FUNCTIONS],
    len: usize,
}

impl Default for VisitedFunctions {
    fn default() -> Self {
        Self {
            symbols: [SymbolId::from_usize(0); MAX_VISITED_FUNCTIONS],
            len: 0,
        }
    }
}

impl VisitedFunctions {
    fn contains(&self, symbol: SymbolId) -> bool {
        self.symbols[..self.len].contains(&symbol)
    }

    fn insert(&mut self, symbol: SymbolId) -> bool {
        if self.len >= MAX_VISITED_FUNCTIONS {
            return false;
        }
        self.symbols[self.len] = symbol;
        self.len += 1;
        true
    }
}

/// Whether every use of `symbol` is a read that runs after the
/// declarator at `declarator`: it follows the declarator in the tree, and
/// any enclosing hoisted function declaration only has live uses that follow
/// the declarator. A read in a function that only its single use can call runs
/// after that use, which counts when it is in the declaration scope.
#[expect(clippy::too_many_arguments)]
pub(in crate::compress) fn reads_follow(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    targets: Option<(&IdSet<NodeId>, &FxHashMap<NodeId, ReferenceId>)>,
    removed_references: &IdSet<ReferenceId>,
    uses: &[ReferenceId],
    symbol: SymbolId,
    declaration_scope: ScopeId,
    declarator: Extent,
) -> bool {
    let (semantic, order) = (context.semantic, context.order);
    let scope_extent = order.extent(semantic.scope(declaration_scope).node);
    uses.iter().all(|id| {
        let reference = semantic.reference(*id);
        if reference.symbol != Some(symbol) || !reference.flags.is_read_only() {
            return false;
        }
        reference_follows(
            ast,
            context,
            targets,
            removed_references,
            reference.node,
            reference.scope,
            declaration_scope,
            scope_extent,
            declarator,
            None,
        )
    })
}

#[expect(clippy::too_many_arguments)]
fn reference_follows(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    targets: Option<(&IdSet<NodeId>, &FxHashMap<NodeId, ReferenceId>)>,
    removed_references: &IdSet<ReferenceId>,
    node: NodeId,
    scope: ScopeId,
    declaration_scope: ScopeId,
    scope_extent: Extent,
    declarator: Extent,
    visited: Option<&mut VisitedFunctions>,
) -> bool {
    let (semantic, order) = (context.semantic, context.order);
    let mut position = order.start(node);
    let mut current = scope;
    // Following more uses than there are functions means that the
    // functions contain each other's uses, so none of them runs.
    let mut moves = targets.map_or(0, |(_, map)| map.len());
    while current != declaration_scope {
        let scope = semantic.scope(current);
        // A function whose use is outside the declaration scope still
        // runs after it is created. It can move there only when the read
        // is replaced; see `inline::scopes_left`.
        if moves != 0
            && let Some((functions, map)) = targets
            && functions.contains(scope.node)
            && let Some(&target) = map.get(&scope.node)
            && scope_extent.contains(order.extent(semantic.reference(target).node))
        {
            if removed_references.contains(target) {
                return true;
            }
            moves -= 1;
            let target = semantic.reference(target);
            position = order.start(target.node);
            current = target.scope;
            continue;
        }
        let Some(parent) = scope.parent else {
            return false;
        };
        // A function declaration is hoisted to the start of the scope
        // that holds it, which can be before the declarator, as for a
        // `var` in a block. It still runs after the declarator when all
        // of its live non-self uses follow the declarator.
        if scope.kind == swc_next_ecma_semantic::scope::ScopeKind::Function
            && let NodeKindData::Function(function) = ast.kind_data(scope.node)
            && function.function_type(ast) == FunctionType::FunctionDeclaration
            && (parent == declaration_scope
                || order
                    .extent(semantic.scope(parent).node)
                    .contains(declarator))
        {
            return match visited {
                Some(visited) => hoisted_function_follows(
                    ast,
                    context,
                    targets,
                    removed_references,
                    function,
                    parent,
                    declaration_scope,
                    scope_extent,
                    declarator,
                    visited,
                ),
                None => hoisted_function_follows_root(
                    ast,
                    context,
                    targets,
                    removed_references,
                    function,
                    parent,
                    declaration_scope,
                    scope_extent,
                    declarator,
                ),
            };
        }
        current = parent;
    }
    position >= declarator.end
}

#[cold]
#[inline(never)]
#[expect(clippy::too_many_arguments)]
fn hoisted_function_follows_root(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    targets: Option<(&IdSet<NodeId>, &FxHashMap<NodeId, ReferenceId>)>,
    removed_references: &IdSet<ReferenceId>,
    function: Function,
    parent: ScopeId,
    declaration_scope: ScopeId,
    scope_extent: Extent,
    declarator: Extent,
) -> bool {
    let mut visited = VisitedFunctions::default();
    hoisted_function_follows(
        ast,
        context,
        targets,
        removed_references,
        function,
        parent,
        declaration_scope,
        scope_extent,
        declarator,
        &mut visited,
    )
}

#[expect(clippy::too_many_arguments)]
fn hoisted_function_follows(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    targets: Option<(&IdSet<NodeId>, &FxHashMap<NodeId, ReferenceId>)>,
    removed_references: &IdSet<ReferenceId>,
    function: Function,
    parent: ScopeId,
    declaration_scope: ScopeId,
    scope_extent: Extent,
    declarator: Extent,
    visited: &mut VisitedFunctions,
) -> bool {
    let semantic = context.semantic;
    let Some(id) = function.id(ast) else {
        return false;
    };
    let Some(fn_symbol) = semantic.symbol_of(id.node_id()) else {
        return false;
    };
    if visited.contains(fn_symbol) {
        return true;
    }
    if !context.in_function.contains(fn_symbol)
        || context.dynamic.contains(semantic, fn_symbol)
        || context.dynamic.is_visible(parent)
    {
        return false;
    }
    if semantic
        .symbol_flags(fn_symbol)
        .contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
        || semantic.declarations(fn_symbol).len() != 1
        || semantic.linked_symbols(fn_symbol).nth(1).is_some()
    {
        return false;
    }
    let fn_decl = semantic.declaration(semantic.symbol_declaration(fn_symbol));
    if fn_decl.scope != parent || !visited.insert(fn_symbol) {
        return false;
    }
    let fn_extent = context.order.extent(function.node_id());
    for &use_id in semantic.uses(fn_symbol) {
        if removed_references.contains(use_id) {
            continue;
        }
        let use_ref = semantic.reference(use_id);
        if use_ref.symbol != Some(fn_symbol) {
            return false;
        }
        if fn_extent.contains(context.order.extent(use_ref.node)) {
            continue;
        }
        if !reference_follows(
            ast,
            context,
            targets,
            removed_references,
            use_ref.node,
            use_ref.scope,
            declaration_scope,
            scope_extent,
            declarator,
            Some(visited),
        ) {
            return false;
        }
    }
    true
}
