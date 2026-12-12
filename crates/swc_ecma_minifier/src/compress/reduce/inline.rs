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

use swc_next_ecma_ast::{
    Ast, AstWtf8, Expr, ExprData, Function, FunctionType, NodeId, NodeKind, NodeKindData, ScopeId,
    SymbolId, VariableDeclarator, VariableKind,
};
use swc_next_ecma_semantic::{Declaration, NameResolution, ReferenceId, Semantic, SymbolFlags};

use super::{
    Constant, Context, Declarations, Declarator, Reduction, cost,
    eval::{ConstInit, Eval, PruneInit},
    unused::{Container, UNUSED_NONE},
};
use crate::{
    compress::{
        inline::MovedFunctions,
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
    /// `Declarations::top_level`.
    holder: Option<NodeId>,
    declarator: VariableDeclarator,
    extent: Extent,
    pub(super) symbol: SymbolId,
    binding: NodeId,
    scope: ScopeId,
    init: Expr,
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

/// Inline candidates parked off the hot path until `apply_undefined` inlines
/// an unpassed IIFE or moved-function parameter as `undefined`.
#[derive(Default)]
pub(super) struct DeferredParamInline {
    pub(super) candidates: Vec<InlineCandidate>,
    pub(super) symbols: IdSet<SymbolId>,
}

impl Reduction {
    /// Collects the bindings declared once by a declarator that runs before
    /// every statement that follows it.
    pub(super) fn collect_inline_candidates(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let semantic = context.semantic;
        for entry in semantic.iter_symbols() {
            let flags = entry.symbol.flags;
            if !flags.intersects(
                SymbolFlags::FUNCTION_SCOPED_VAR
                    | SymbolFlags::BLOCK_SCOPED_VAR
                    | SymbolFlags::CONST_VAR,
            ) || flags.intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
                || !context.in_function.contains(entry.id)
                || semantic.uses(entry.id).is_empty()
            {
                continue;
            }
            let mut iter = semantic.declarations(entry.id);
            let (Some(declaration), None) = (iter.next(), iter.next()) else {
                continue;
            };
            let Some(declarator) = declarations.statement(entry.id, declaration.node) else {
                continue;
            };
            self.try_push_inline_candidate(
                ast,
                context,
                declarations,
                entry.id,
                entry.symbol.name,
                declaration,
                declarator,
            );
        }
        self.finish_inline_candidates(ast, context, declarations);
    }

    #[expect(clippy::too_many_arguments)]
    pub(super) fn try_push_inline_candidate(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
        name: AstWtf8,
        declaration: Declaration,
        declarator: Declarator,
    ) {
        if !declarator.may_be_const_init(
            context.has_replaced_members || self.has_record_candidates,
            !context.removed_code.is_empty(),
        ) && !declarator.is_object_init()
        {
            return;
        }
        let Some(init) = declarator.init else {
            return;
        };
        let semantic = context.semantic;
        // A `var` declaration can join the top level when a branch is
        // decided.
        let (dominates, var_holder) = match declarator.kind {
            VariableKind::Var => (declarator.is_joinable(), Some(declarator.holder.node_id())),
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
        if !dominates || semantic.uses(symbol).is_empty() {
            return;
        }
        if declarator.is_object_init() {
            // `arguments` can also name the arguments object, and a value
            // in place of `__proto__` in `{ __proto__ }` sets the prototype.
            if matches!(ast.get_wtf8(name).as_bytes(), b"arguments" | b"__proto__") {
                return;
            }
            if let ExprData::ObjectExpression(object) = ast.expr_data(skip_parentheses(ast, init)) {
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
            return;
        }
        let init_kind = self.classify_const_init(ast, context, declarations, init);
        if init_kind == ConstInit::Never {
            return;
        }
        if init_kind == ConstInit::NeedsParam
            && (!context.options.iife_params
                || (declarations.iife_calls.is_empty() && !self.moved.has_may_move()))
        {
            return;
        }
        // `arguments` can also name the arguments object, and a value
        // in place of `__proto__` in `{ __proto__ }` sets the prototype.
        if matches!(ast.get_wtf8(name).as_bytes(), b"arguments" | b"__proto__") {
            return;
        }
        let candidate = InlineCandidate {
            holder: var_holder,
            declarator: declarator.node,
            extent: declarator.extent,
            symbol,
            binding: declaration.node,
            scope: declaration.scope,
            init,
        };
        if context.not_read_only.contains(symbol) {
            let dormant = self.dormant_written.get_or_insert_default();
            dormant.symbols.insert(symbol);
            dormant.candidates.push(candidate);
        } else if init_kind == ConstInit::NeedsParam {
            let deferred = self.deferred_param.get_or_insert_default();
            deferred.symbols.insert(symbol);
            deferred.candidates.push(candidate);
        } else {
            self.inline_candidate_symbols.insert(symbol);
            self.inline_candidates.push(candidate);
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
        let need_recheck = dead_code && self.decided_with != 0;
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
                        if reference.resolution() == NameResolution::Resolved(symbol) {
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
                for candidate in dormant.dropped.drain(..) {
                    self.inline_candidate_symbols.insert(candidate.symbol);
                    if dead_code {
                        let symbol = candidate.symbol;
                        for &use_id in semantic.uses(symbol) {
                            let reference = semantic.reference(use_id);
                            if reference.resolution() == NameResolution::Resolved(symbol) {
                                self.inline_candidate_reads.insert(reference.node);
                            }
                        }
                    }
                    self.inline_candidates.push(candidate);
                }
            }
            self.inline_candidates
                .sort_unstable_by_key(|candidate| candidate.extent.start);
            self.has_inline_candidates = !self.inline_candidates.is_empty();
            self.compared_reads_computed = false;
            self.compared_reads.clear();
        }
        if !dormant.candidates.is_empty() {
            self.dormant_written = Some(dormant);
        }
    }

    /// Restores parameter-dependent inline candidates after `apply_undefined`
    /// inlines at least one unpassed parameter as `undefined`.
    #[cold]
    #[inline(never)]
    pub(super) fn restore_param_candidates(&mut self, context: &Context<'_, '_>) {
        let Some(deferred) = self.deferred_param.take() else {
            return;
        };
        if deferred.candidates.is_empty() {
            return;
        }
        let semantic = context.semantic;
        let dead_code = context.options.dead_code;
        for candidate in deferred.candidates {
            let symbol = candidate.symbol;
            if self.removed_symbols.contains(symbol) || self.inlined_symbols.contains(symbol) {
                continue;
            }
            self.inline_candidate_symbols.insert(symbol);
            if dead_code {
                for &use_id in semantic.uses(symbol) {
                    let reference = semantic.reference(use_id);
                    if reference.resolution() == NameResolution::Resolved(symbol) {
                        self.inline_candidate_reads.insert(reference.node);
                    }
                }
            }
            self.inline_candidates.push(candidate);
        }
        self.inline_candidates
            .sort_unstable_by_key(|candidate| candidate.extent.start);
        self.has_inline_candidates = !self.inline_candidates.is_empty();
        self.compared_reads_computed = false;
        self.compared_reads.clear();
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
        if self.inline_candidates.is_empty() {
            self.has_inline_candidates = false;
            return;
        }
        // An initializer can read a binding inlined before it.
        self.inline_candidates
            .sort_unstable_by_key(|candidate| candidate.extent.start);
        let has_param_inlines = context.options.iife_params
            && (!declarations.iife_calls.is_empty() || self.moved.has_may_move());
        let mut candidates = std::mem::take(&mut self.inline_candidates);
        let mut write = 0;
        for read in 0..candidates.len() {
            let candidate = candidates[read];
            match self.classify_prune_init(ast, context, candidate.init) {
                PruneInit::Keep => {
                    candidates[write] = candidate;
                    write += 1;
                }
                PruneInit::NeedsDormant => {
                    self.inline_candidate_symbols.remove(candidate.symbol);
                    if let Some(dormant) = self.dormant_written.as_deref_mut() {
                        dormant.dropped.push(candidate);
                    }
                }
                PruneInit::NeedsParam => {
                    self.inline_candidate_symbols.remove(candidate.symbol);
                    if has_param_inlines {
                        let deferred = self.deferred_param.get_or_insert_default();
                        deferred.symbols.insert(candidate.symbol);
                        deferred.candidates.push(candidate);
                    }
                }
                PruneInit::Drop => {
                    self.inline_candidate_symbols.remove(candidate.symbol);
                }
            }
        }
        candidates.truncate(write);
        self.inline_candidates = candidates;
        self.has_inline_candidates = !self.inline_candidates.is_empty();
        if context.options.dead_code && self.has_inline_candidates {
            let semantic = context.semantic;
            for candidate in &self.inline_candidates {
                let symbol = candidate.symbol;
                for &use_id in semantic.uses(symbol) {
                    let reference = semantic.reference(use_id);
                    if reference.resolution() == NameResolution::Resolved(symbol) {
                        self.inline_candidate_reads.insert(reference.node);
                    }
                }
            }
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
                if reference.resolution() == NameResolution::Resolved(symbol) {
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
        let has_param_inlines = context.options.iife_params
            && (!declarations.iife_calls.is_empty() || self.moved.has_may_move());
        let mut write = 0;
        for read in 0..candidates.len() {
            let candidate = candidates[read];
            let InlineCandidate {
                holder,
                declarator,
                extent,
                symbol,
                binding,
                scope,
                init,
            } = candidate;
            if self.removed_symbols.contains(symbol) || self.inlined_symbols.contains(symbol) {
                continue;
            }
            if holder.is_some_and(|holder| !declarations.top_level.contains(holder)) {
                candidates[write] = candidate;
                write += 1;
                continue;
            }
            // Cheap checks first: most initializers are not constant.
            let value = match self.eval::<true, false, false>(ast, context, declarations, init) {
                Eval::Constant(value) => value,
                Eval::Pending => {
                    candidates[write] = candidate;
                    write += 1;
                    continue;
                }
                Eval::Never => {
                    self.inline_candidate_symbols.remove(symbol);
                    if has_dormant && let Some(dormant) = self.dormant_written.as_deref_mut() {
                        dormant.dropped.push(candidate);
                    }
                    if has_param_inlines {
                        let deferred = self.deferred_param.get_or_insert_default();
                        deferred.symbols.insert(symbol);
                        deferred.candidates.push(candidate);
                    }
                    continue;
                }
            };
            let Some(cost) = cost(value, context.options.booleans) else {
                continue;
            };
            let live: &[ReferenceId] = if self.removed_count == 0 {
                semantic.uses(symbol)
            } else {
                uses.clear();
                uses.extend(self.live_uses(semantic, symbol));
                &uses
            };
            if live.is_empty() {
                continue;
            }
            debug_assert!(
                live.iter()
                    .all(|&id| semantic.reference(id).flags.is_read_only())
            );
            let name = (context.name_length)(ast, binding);
            // The declarator `a=value,` is removed.
            let limit = live.len() * name + name + cost + 2;
            if live.len().saturating_mul(cost) > limit {
                if !context.options.evaluate
                    || !reads_follow(
                        ast,
                        context,
                        &self.moved,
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
                &self.moved,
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
            self.removed.insert(binding);
            self.constant_bindings.insert(binding);
            self.inlined_symbols.insert(symbol);
            if let Some(state) = self.unused_states.get_mut(symbol.index()) {
                *state = UNUSED_NONE;
            }
            changed = true;
            for &id in live {
                let node = semantic.reference(id).node;
                self.inlined.insert(node, constant);
                self.inlined_set.insert(node);
            }
            // The reads and writes in the removed declarator are removed.
            let mut ready = std::mem::take(&mut self.ready);
            self.remove_references(
                ast,
                context,
                declarations,
                Container::Declarator(declarator),
                &mut ready,
            );
            self.ready = ready;
        }
        candidates.truncate(write);
        self.has_inline_candidates = !candidates.is_empty();
        self.inline_candidates = candidates;
        changed
    }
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
    moved: &MovedFunctions,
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
        if reference.resolution() != NameResolution::Resolved(symbol)
            || !reference.flags.is_read_only()
        {
            return false;
        }
        reference_follows(
            ast,
            context,
            moved,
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
    moved: &MovedFunctions,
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
    let mut moves = moved.targets.len();
    while current != declaration_scope {
        let scope = semantic.scope(current);
        // A function whose use is outside the declaration scope still
        // runs after it is created. It can move there only when the read
        // is replaced; see `inline::scopes_left`.
        if moves != 0
            && moved.functions.contains(scope.node)
            && let Some(&target) = moved.targets.get(&scope.node)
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
        if let NodeKindData::Function(function) = ast.kind_data(scope.node)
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
                    moved,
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
                    moved,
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
    moved: &MovedFunctions,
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
        moved,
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
    moved: &MovedFunctions,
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
    let fn_info = semantic.symbol(fn_symbol);
    if fn_info.flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
        || semantic.declarations(fn_symbol).len() != 1
        || semantic.linked_symbols(fn_symbol).nth(1).is_some()
    {
        return false;
    }
    let fn_decl = semantic.declaration(fn_info.declaration);
    if fn_decl.scope != parent || !visited.insert(fn_symbol) {
        return false;
    }
    let fn_extent = context.order.extent(function.node_id());
    for &use_id in semantic.uses(fn_symbol) {
        if removed_references.contains(use_id) {
            continue;
        }
        let use_ref = semantic.reference(use_id);
        if use_ref.resolution() != NameResolution::Resolved(fn_symbol) {
            return false;
        }
        if fn_extent.contains(context.order.extent(use_ref.node)) {
            continue;
        }
        if !reference_follows(
            ast,
            context,
            moved,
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
