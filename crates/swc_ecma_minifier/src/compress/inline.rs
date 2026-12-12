//! Moves single-use local functions to their only reference (`reduce_funcs`).
//!
//! Avoids moving into loops, deeply nested scopes, or calls annotated with
//! `/* #__NOINLINE__ */`.
//!
//! ```js
//! // Before
//! function f(a) { return a + 1; }
//! f(x);
//!
//! // After
//! (function(a) { return a + 1; })(x);
//! ```

use std::cell::Cell;

use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_allocator::{Idx, vec::ArenaVec};
use swc_next_ecma_ast::{
    Ast, BindingIdentifier, BindingPattern, CallExpression, CommentKind, Expr, ExprData,
    FormalParameters, FunctionType, IdentifierReference, JsxIdentifier, NodeId, NodeKind,
    NodeKindData, ScopeId, Span, Stmt, SymbolId, VariableKind, Visit, VisitWith,
};
use swc_next_ecma_semantic::{
    NameResolution, ReferenceId, Semantic, Symbol, SymbolFlags, scope::ScopeKind,
};

use super::{
    collapse::has_annotation,
    order::{CONTAINER_BIT, Extent},
    reduce::{Context, Declarations, Declarator, keeps_left, reads_follow},
    value::{Value, skip_parentheses},
};
use crate::{id_set::IdSet, mangle::Renames};

/// The uses of a binding outside removed code.
#[derive(Clone, Copy)]
pub(super) enum LiveUses {
    None,
    One(ReferenceId),
    Many,
}

/// Single-use functions, and the moves decided for them.
#[derive(Default)]
pub(super) struct MovedFunctions {
    /// The only uses of functions that do not move because the use is in a
    /// nested function or class. `inline` keeps a call that would move such
    /// a use out of its function, which only a second pass would move then;
    /// see `iife`.
    pub(super) nested_uses: IdSet<NodeId>,
    /// The function that replaces each moved reference.
    pub(super) uses: FxHashMap<NodeId, Expr>,
    /// The keys of `uses`, which the traversal tests for each reference.
    pub(super) use_nodes: IdSet<NodeId>,
    /// Function declarations that are removed, by function node.
    pub(super) declarations: IdSet<NodeId>,
    /// Bindings whose declarators are removed.
    pub(super) declarators: IdSet<NodeId>,
    /// The only use of each function that may move, by function node. Only
    /// that use can call such a function, so its code runs after the use is
    /// evaluated, whether or not the function moves.
    pub(super) targets: FxHashMap<NodeId, ReferenceId>,
    /// The keys of `targets`.
    pub(super) functions: IdSet<NodeId>,
    /// Bindings that keep a function from moving because they shadow one of
    /// its free names, by binding. `collapse_vars` keeps them, so a repeated
    /// pass makes the same decision.
    pub(super) blockers: IdSet<NodeId>,
    candidates: Vec<Candidate>,
    /// Eligible single-use variable-declared functions indexed by their only
    /// use reference; see `candidate_function`.
    candidate_functions: FxHashMap<ReferenceId, Expr>,
    /// Symbols currently in `pending` or `candidate_functions` that could
    /// still yield an eligible `candidate_function`.
    may_move: IdSet<SymbolId>,
    /// Functions that stay in place, by function node, because a call of
    /// the function or of an alias of it has a `/*@__NOINLINE__*/`
    /// annotation.
    kept: IdSet<NodeId>,
    /// Number of functions inserted into `kept`.
    kept_count: usize,
    /// Bindings that may name a function, until they have one use left
    /// outside removed code. Each has a flag that is set when the binding
    /// must be checked again on every update: a new binding, or one whose
    /// check is not decided yet (`Found::NotYet`), such as an alias of a
    /// binding with more than one use left, or a `var` declarator in a block
    /// that can still join the top level. Without the flag, the binding had
    /// more than one use left and is checked again only when it loses a use.
    pending: Vec<(SymbolId, bool)>,
    /// Incremented whenever `uses` changes in `decide`.
    uses_version: u32,
    loops: Loops,
    /// Slot index in `renames.names` printed as `await`, if any, computed
    /// lazily only when an arrow function with parameters is inspected.
    await_slot: Option<Option<usize>>,
}

impl MovedFunctions {
    /// Collects the local bindings that may name a function that moves.
    pub(super) fn collect(
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) -> Self {
        let semantic = context.semantic;
        let fn_count = declarations
            .single_function_symbols()
            .size_hint()
            .1
            .unwrap_or(0);
        let total_hint = fn_count + declarations.fn_or_alias_declarators.len();
        let mut may_move = if total_hint > 64 {
            IdSet::with_capacity(semantic.iter_symbols().size_hint().1.unwrap_or(0))
        } else {
            IdSet::default()
        };
        let mut pending = if total_hint > 64 {
            Vec::with_capacity(total_hint)
        } else {
            Vec::new()
        };
        for symbol in declarations.single_function_symbols() {
            if !context.in_function.contains(symbol)
                || semantic.uses(symbol).is_empty()
                || semantic.declarations(symbol).len() != 1
            {
                continue;
            }
            let symbol_data = semantic.symbol(symbol);
            if !symbol_data.flags.contains(SymbolFlags::FUNCTION)
                || (symbol_data.name.len() == 9
                    && matches!(
                        ast.get_wtf8(symbol_data.name).as_bytes(),
                        b"arguments" | b"__proto__"
                    ))
            {
                continue;
            }
            debug_assert!(
                declarations
                    .function(symbol, semantic.declaration(symbol_data.declaration).node)
                    .is_some()
            );
            if may_move.insert(symbol) {
                pending.push((symbol, true));
            }
        }
        for &symbol in &declarations.fn_or_alias_declarators {
            let symbol_data = semantic.symbol(symbol);
            if may_name_function(ast, context, declarations, symbol, symbol_data)
                && may_move.insert(symbol)
            {
                pending.push((symbol, true));
            }
        }
        if pending.is_empty() {
            return Self::default();
        }
        Self {
            may_move,
            pending,
            loops: Loops::new(&declarations.loops),
            ..Self::default()
        }
    }

    /// Monotonic counter incremented whenever `uses` changes.
    #[inline]
    pub(super) fn uses_version(&self) -> u32 {
        self.uses_version
    }

    /// The function that a candidate variable read by `use_id` names, when
    /// the variable holds it whenever the use runs: its declarator is at the
    /// top level of its function, see `function_of`, and the use follows the
    /// declarator outside nested functions and classes, which can run
    /// earlier.
    pub(super) fn candidate_function(&self, use_id: ReferenceId) -> Option<Expr> {
        if self.candidate_functions.is_empty() {
            return None;
        }
        self.candidate_functions.get(&use_id).copied()
    }

    /// Whether any single-use function candidate has been collected.
    pub(super) fn has_candidates(&self) -> bool {
        !self.candidates.is_empty()
    }

    /// Whether any single-use variable-declared function is currently eligible
    /// for `candidate_function`.
    pub(super) fn has_candidate_functions(&self) -> bool {
        !self.candidate_functions.is_empty()
    }

    /// Whether any symbol is still pending or already eligible for
    /// `candidate_function`.
    pub(super) fn has_may_move(&self) -> bool {
        !self.pending.is_empty() || !self.candidate_functions.is_empty()
    }

    /// Whether `symbol` is still pending or already eligible for
    /// `candidate_function`.
    pub(super) fn may_move(&self, symbol: SymbolId) -> bool {
        self.may_move.contains(symbol)
    }

    /// Symbols that may still move if their live use count drops to one.
    pub(super) fn pending_symbols(&self) -> impl Iterator<Item = SymbolId> + '_ {
        self.pending.iter().map(|&(symbol, _)| symbol)
    }

    /// Adds the functions whose bindings have one use left outside removed
    /// code as candidates. Uses are only ever removed, so such a binding
    /// keeps that use or loses it.
    ///
    /// A binding that had more than one use left keeps them unless `lost`
    /// accepts it, so only those, new bindings, and bindings whose check was
    /// not decided yet are checked again.
    pub(super) fn update(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        live: &dyn Fn(SymbolId) -> LiveUses,
        lost: &dyn Fn(SymbolId) -> bool,
    ) {
        let mut pending = std::mem::take(&mut self.pending);
        pending.retain_mut(|(symbol, waits)| {
            let symbol = *symbol;
            if !*waits && !lost(symbol) {
                return true;
            }
            let use_id = match live(symbol) {
                LiveUses::One(use_id) => use_id,
                LiveUses::None => {
                    self.may_move.remove(symbol);
                    return false;
                }
                LiveUses::Many => {
                    *waits = false;
                    return true;
                }
            };
            let found = candidate(
                ast,
                context,
                declarations,
                &self.loops,
                &mut self.await_slot,
                live,
                symbol,
                use_id,
            );
            match found {
                Found::Candidate(candidate) => {
                    let function = candidate.function.node_id();
                    // An alias holds the function until its own use.
                    if candidate.source.is_some() {
                        self.targets.insert(function, candidate.use_id);
                    } else {
                        self.targets.entry(function).or_insert(candidate.use_id);
                    }
                    self.functions.insert(function);
                    if let Some(func) = eligible_candidate_function(context.semantic, &candidate) {
                        self.candidate_functions.insert(candidate.use_id, func);
                    } else {
                        self.may_move.remove(symbol);
                    }
                    self.candidates.push(candidate);
                    false
                }
                Found::Kept(function) => {
                    if self.kept.insert(function.node_id()) {
                        self.kept_count += 1;
                    }
                    self.may_move.remove(symbol);
                    false
                }
                Found::Never => {
                    self.may_move.remove(symbol);
                    false
                }
                Found::Nested(use_node) => {
                    self.nested_uses.insert(use_node);
                    self.may_move.remove(symbol);
                    false
                }
                Found::NotYet => {
                    *waits = true;
                    true
                }
            }
        });
        self.pending = pending;
    }

    /// Decides which functions move, after unused declarations and inlined
    /// reads are found. A removed binding does not shadow, a removed or
    /// replaced read is not shadowed, and a removed function does not move. An alias
    /// moves only when the function it names moves to it.
    ///
    /// When moves were decided before, the new decision applies only if
    /// every function that moved still moves. Returns whether it applies.
    pub(super) fn decide<'s, 'a>(
        &mut self,
        ast: &Ast<'a>,
        context: &Context<'s, 'a>,
        removed: &dyn Fn(SymbolId) -> bool,
        replaced: &dyn Fn(ReferenceId) -> bool,
        state: &mut Option<Box<MoveDecisionState<'s>>>,
    ) -> bool {
        let semantic = context.semantic;
        let candidates_unchanged = state
            .as_deref()
            .is_some_and(|state| state.valid && self.candidates.len() == state.candidates_len);
        let candidates = if candidates_unchanged {
            std::mem::take(&mut self.candidates)
        } else {
            let prev_len = self.candidates.len();
            let candidates = without_carried_private_names(std::mem::take(&mut self.candidates));
            let candidates = without_moved_await_operators(ast, context, candidates);
            let candidates = without_deep_moves(semantic, &self.functions, candidates);
            if candidates.len() != prev_len && !self.candidate_functions.is_empty() {
                self.candidate_functions.clear();
                for candidate in &candidates {
                    if let Some(func) = eligible_candidate_function(semantic, candidate) {
                        self.candidate_functions.insert(candidate.use_id, func);
                    }
                }
            }
            candidates
        };
        if state.is_none() && candidates.is_empty() {
            return true;
        }
        let state = state.get_or_insert_with(|| Box::new(MoveDecisionState::default()));
        let can_resume = candidates_unchanged
            && self.kept_count == state.kept_count
            && state
                .moving
                .iter()
                .all(|&index| !removed(candidates[index].symbol));
        if can_resume && !state.still_shadowed {
            self.candidates = candidates;
            return true;
        }
        let prev_moving_len = state.moving.len();
        let still_shadowed = if candidates.is_empty() {
            state.shadowed.clear();
            state.can_move.clear();
            state.moving.clear();
            false
        } else {
            // A function that moves leaves its scope, so its name shadows no
            // other function, and its use is replaced, so a binding cannot
            // shadow the use. Only these moves count, so decisions repeat until
            // no more functions move. A round only adds moves, as it finds fewer
            // shadowed names, so this ends with decisions that agree with the
            // moves they assume.
            //
            // With `keep_fn_names`, a moved function declaration keeps its name,
            // which then binds inside the function and can shadow the free names
            // of functions that move into it. Its name still counts in its
            // scope, which holds the function's scope or is the declaration
            // scope of the functions that move into it.
            let keeps_name = |symbol: SymbolId| {
                context.options.keep_fn_names
                    && semantic
                        .symbol(symbol)
                        .flags
                        .contains(SymbolFlags::FUNCTION)
            };
            let has_between = if can_resume {
                state.shadow_ctx.is_some()
            } else {
                let any_between = candidates
                    .iter()
                    .any(|candidate| !candidate.between.is_empty());
                if any_between {
                    match &mut state.shadow_ctx {
                        Some(ctx) => {
                            if !candidates_unchanged {
                                ctx.set_candidates(&candidates);
                            }
                        }
                        None => {
                            state.shadow_ctx = Some(Box::new(ShadowContext::new(
                                context.order,
                                semantic,
                                context.renames,
                                &candidates,
                            )));
                        }
                    }
                }
                any_between
            };
            let mut first_round = if can_resume {
                debug_assert_eq!(state.leaving_count, state.moving.len());
                false
            } else {
                state.shadowed.clear();
                state.shadowed.resize(candidates.len(), None);
                if !candidates_unchanged {
                    state.can_move.clear();
                    state.can_move.resize(candidates.len(), None);
                }
                state.moving.clear();
                state.leaving.clear();
                state.replaced_uses.clear();
                state.leaving_count = 0;
                true
            };
            let mut leaving_unchanged = can_resume;
            let mut still_shadowed;
            loop {
                let (unshadowed, round_still_shadowed) = if has_between {
                    state.shadow_ctx.as_mut().unwrap().update(
                        ast,
                        context,
                        &|symbol| {
                            removed(symbol) || state.leaving.contains(symbol) && !keeps_name(symbol)
                        },
                        &|id| replaced(id) || state.replaced_uses.contains(id),
                        &|index| state.leaving.contains(candidates[index].symbol),
                        &candidates,
                        first_round,
                        leaving_unchanged,
                        &mut state.shadowed,
                    )
                } else {
                    (false, false)
                };
                still_shadowed = round_still_shadowed;
                if !first_round && !unshadowed {
                    break;
                }
                self.moving(
                    ast,
                    context,
                    removed,
                    &candidates,
                    &state.shadowed,
                    &mut state.can_move,
                    &mut state.moving,
                    &mut state.moved,
                    &mut state.aliases,
                );
                if state.moving.len() == state.leaving_count || !still_shadowed {
                    break;
                }
                state.leaving.clear();
                state.replaced_uses.clear();
                state.leaving_count = 0;
                for &index in &state.moving {
                    if state.leaving.insert(candidates[index].symbol) {
                        state.leaving_count += 1;
                    }
                    state.replaced_uses.insert(candidates[index].use_id);
                }
                first_round = false;
                leaving_unchanged = false;
            }
            still_shadowed
        };
        if can_resume && state.moving.len() == prev_moving_len {
            self.blockers.clear();
            for shadow in state.shadowed.iter().flatten() {
                for declaration in semantic.declarations(shadow.blocker) {
                    self.blockers.insert(declaration.node);
                }
            }
            state.still_shadowed = still_shadowed;
            self.candidates = candidates;
            return true;
        }
        // A function that is removed now does not need to move.
        if !can_resume && !self.uses.is_empty() {
            let mut uses = IdSet::default();
            for &index in &state.moving {
                uses.insert(semantic.reference(candidates[index].use_id).node);
            }
            for candidate in &candidates {
                if removed(candidate.symbol) {
                    uses.insert(semantic.reference(candidate.use_id).node);
                }
            }
            if !self.uses.keys().all(|node| uses.contains(*node)) {
                state.valid = false;
                self.candidates = candidates;
                return false;
            }
        }
        let had_uses = !self.uses.is_empty();
        self.uses.clear();
        self.use_nodes.clear();
        self.declarations.clear();
        self.declarators.clear();
        self.blockers.clear();
        if state.moving.len() > 64 {
            self.uses.reserve(state.moving.len());
            let node_count = ast.node_count();
            self.use_nodes.grow_to(node_count);
            self.declarations.grow_to(node_count);
        }
        for shadow in state.shadowed.iter().flatten() {
            for declaration in semantic.declarations(shadow.blocker) {
                self.blockers.insert(declaration.node);
            }
        }
        for &index in &state.moving {
            self.insert(semantic, &candidates[index]);
        }
        if had_uses || !self.uses.is_empty() {
            self.uses_version = self.uses_version.wrapping_add(1);
        }
        state.candidates_len = candidates.len();
        state.kept_count = self.kept_count;
        state.still_shadowed = still_shadowed;
        state.valid = true;
        self.candidates = candidates;
        true
    }

    /// The candidates that move, by index, given which ones a binding
    /// shadows. An alias moves only when the function it names moves to it.
    #[expect(clippy::too_many_arguments)]
    fn moving(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        removed: &dyn Fn(SymbolId) -> bool,
        candidates: &[Candidate],
        shadowed: &[Option<Shadow>],
        can_move: &mut [Option<bool>],
        moving: &mut Vec<usize>,
        moved: &mut IdSet<SymbolId>,
        aliases: &mut Vec<usize>,
    ) {
        moving.clear();
        moved.clear();
        aliases.clear();
        for (index, (candidate, shadowed)) in candidates.iter().zip(shadowed).enumerate() {
            if shadowed.is_some()
                || removed(candidate.symbol)
                || self.kept.contains(candidate.function.node_id())
            {
                continue;
            }
            let eligible = *can_move[index].get_or_insert_with(|| {
                // A declaration is hoisted, so its use can be anywhere. A
                // binding holds the function after its declarator runs.
                candidate.declarator.is_none_or(|declarator| {
                    reads_follow(
                        ast,
                        context,
                        self,
                        &[candidate.use_id],
                        candidate.symbol,
                        candidate.scope,
                        declarator,
                    )
                })
            });
            if !eligible {
                continue;
            }
            if candidate.source.is_some() {
                aliases.push(index);
            } else {
                moving.push(index);
                moved.insert(candidate.symbol);
            }
        }
        loop {
            let before = aliases.len();
            aliases.retain(|&index| {
                let candidate = &candidates[index];
                let ready = candidate
                    .source
                    .is_some_and(|source| moved.contains(source));
                if ready {
                    moving.push(index);
                    moved.insert(candidate.symbol);
                }
                !ready
            });
            if aliases.len() == before {
                break;
            }
        }
    }

    fn insert(&mut self, semantic: &Semantic<'_>, candidate: &Candidate) {
        let function = candidate.function;
        match candidate.declarator {
            Some(_) => self.declarators.insert(candidate.binding),
            None => self.declarations.insert(function.node_id()),
        };
        let node = semantic.reference(candidate.use_id).node;
        self.uses.insert(node, function);
        self.use_nodes.insert(node);
    }
}

/// The candidates without those that cross a class and hold the use of a
/// candidate with a private name, directly or through other candidates. A
/// function moves with the code that holds its use, so it could move into
/// the class too.
fn without_carried_private_names(candidates: Vec<Candidate>) -> Vec<Candidate> {
    if !candidates.iter().any(|candidate| candidate.private)
        || !candidates.iter().any(|candidate| candidate.crosses_class)
    {
        return candidates;
    }
    let mut private: Vec<bool> = candidates
        .iter()
        .map(|candidate| candidate.private)
        .collect();
    let mut by_use: Vec<usize> = (0..candidates.len()).collect();
    by_use.sort_unstable_by_key(|&index| candidates[index].use_extent.start);
    // Each round finds the candidates one more level out.
    loop {
        let mut changed = false;
        for (index, candidate) in candidates.iter().enumerate() {
            if private[index] {
                continue;
            }
            let first = by_use.partition_point(|&nested| {
                candidates[nested].use_extent.start < candidate.extent.start
            });
            if by_use[first..]
                .iter()
                .take_while(|&&nested| candidates[nested].use_extent.start < candidate.extent.end)
                .any(|&nested| private[nested])
            {
                private[index] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    candidates
        .into_iter()
        .zip(private)
        .filter(|(candidate, private)| !(candidate.crosses_class && *private))
        .map(|(candidate, _)| candidate)
        .collect()
}

/// The candidates without arrow functions that name `await` in their
/// parameters and could move into the parameters of another arrow function
/// that moves to where `await` is an operator. The parameters of an arrow
/// function take the context of the enclosing function, so the moved names
/// would take the context of the new position. Whether the other function
/// moves is not known yet, so any candidate counts.
fn without_moved_await_operators(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    candidates: Vec<Candidate>,
) -> Vec<Candidate> {
    if !candidates.iter().any(|candidate| candidate.await_params) {
        return candidates;
    }
    let mut arrows: FxHashMap<NodeId, Vec<usize>> = FxHashMap::default();
    for (index, candidate) in candidates.iter().enumerate() {
        if matches!(
            ast.expr_data(candidate.function),
            ExprData::ArrowFunctionExpression(_)
        ) {
            arrows
                .entry(candidate.function.node_id())
                .or_default()
                .push(index);
        }
    }
    let results = vec![Cell::new(None); candidates.len()];
    let keep: Vec<bool> = candidates
        .iter()
        .enumerate()
        .map(|(index, candidate)| {
            !candidate.await_params
                || !moved_awaits(ast, context, &candidates, &arrows, &results, index, 0)
        })
        .collect();
    candidates
        .into_iter()
        .zip(keep)
        .filter_map(|(candidate, keep)| keep.then_some(candidate))
        .collect()
}

/// Whether `await` is an operator at the use of a candidate, by index, if
/// the arrow functions that are candidates move. A chain too deep counts as
/// one.
fn moved_awaits(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    candidates: &[Candidate],
    arrows: &FxHashMap<NodeId, Vec<usize>>,
    results: &[Cell<Option<bool>>],
    index: usize,
    depth: u32,
) -> bool {
    if let Some(result) = results[index].get() {
        return result;
    }
    if depth >= 32 {
        return true;
    }
    let candidate = &candidates[index];
    let result = awaits_at(
        ast,
        context,
        &candidate.between,
        candidate.use_extent,
        &|node| {
            arrows.get(&node).is_some_and(|holders| {
                holders.iter().any(|&holder| {
                    moved_awaits(ast, context, candidates, arrows, results, holder, depth + 1)
                })
            })
        },
    );
    results[index].set(Some(result));
    result
}

/// The most functions that may enclose the use of a function that moves, so
/// that a long chain of single-use functions does not become function
/// expressions nested too deeply for a parser.
const MAX_MOVE_DEPTH: u32 = 64;

/// Candidate indices sharing a function node in `without_deep_moves`.
enum Holders {
    One(usize),
    Many(Vec<usize>),
}

impl Holders {
    fn push(&mut self, index: usize) {
        match self {
            Self::One(first) => *self = Self::Many(vec![*first, index]),
            Self::Many(list) => list.push(index),
        }
    }

    fn as_slice(&self) -> &[usize] {
        match self {
            Self::One(first) => std::slice::from_ref(first),
            Self::Many(list) => list,
        }
    }
}

const DEPTH_UNCOMPUTED: u32 = u32::MAX;
const DEPTH_FINDING: u32 = u32::MAX - 1;

/// The candidates without those whose use, after the moves of the
/// candidates that hold it, is enclosed by `MAX_MOVE_DEPTH` functions or
/// more. A function that stays in place holds the functions that move into
/// it at its declaration, so the nesting starts again there. Whether a
/// candidate moves is not known yet, so every other candidate counts as a
/// move, which can only overcount the depth, except in functions that hold
/// each other's uses, which no code reaches.
fn without_deep_moves(
    semantic: &Semantic<'_>,
    candidate_functions: &IdSet<NodeId>,
    candidates: Vec<Candidate>,
) -> Vec<Candidate> {
    if candidates.is_empty() {
        return candidates;
    }
    // Fast path: when no candidate's use sits inside another candidate function
    // (and no use is nested at or past `MAX_MOVE_DEPTH`), skip building the
    // holder map and DFS buffers altogether.
    let mut fallback_start = None;
    for (index, candidate) in candidates.iter().enumerate() {
        let mut depth = 0u32;
        let mut scope = Some(semantic.reference(candidate.use_id).scope);
        while let Some(id) = scope {
            let data = semantic.scope(id);
            if data.kind == ScopeKind::Function {
                if candidate_functions.contains(data.node) {
                    fallback_start = Some(index);
                    break;
                }
                depth += 1;
                if depth >= MAX_MOVE_DEPTH {
                    fallback_start = Some(index);
                    break;
                }
            }
            scope = data.parent;
        }
        if fallback_start.is_some() {
            break;
        }
    }
    let Some(fallback_start) = fallback_start else {
        return candidates;
    };
    let mut functions: FxHashMap<NodeId, Holders> =
        FxHashMap::with_capacity_and_hasher(candidates.len(), Default::default());
    for (index, candidate) in candidates.iter().enumerate() {
        functions
            .entry(candidate.function.node_id())
            .and_modify(|holders| holders.push(index))
            .or_insert(Holders::One(index));
    }
    // The functions that enclose each use, once found (`DEPTH_UNCOMPUTED` before
    // visiting, `DEPTH_FINDING` while on the active DFS path). Candidates
    // before `fallback_start` were already proved `< MAX_MOVE_DEPTH` unless a
    // later candidate depends on them, in which case they are resolved lazily.
    let mut depths = vec![DEPTH_UNCOMPUTED; candidates.len()];
    let mut stack = Vec::new();
    let mut any_too_deep = false;
    for start in fallback_start..candidates.len() {
        if depths[start] != DEPTH_UNCOMPUTED {
            continue;
        }
        depths[start] = DEPTH_FINDING;
        if let Some(depth) = use_depth(
            semantic,
            &candidates[start],
            candidate_functions,
            &functions,
            &depths,
            &mut stack,
        ) {
            depths[start] = depth;
            if depth >= MAX_MOVE_DEPTH {
                any_too_deep = true;
            }
            continue;
        }
        // Re-check `start` after the dependencies pushed above finish.
        let deps_len = stack.len();
        stack.push(start);
        stack.rotate_right(1);
        debug_assert_eq!(stack[0], start);
        debug_assert_eq!(stack.len(), deps_len + 1);
        while let Some(&index) = stack.last() {
            if depths[index] < DEPTH_FINDING {
                stack.pop();
                continue;
            }
            depths[index] = DEPTH_FINDING;
            if let Some(depth) = use_depth(
                semantic,
                &candidates[index],
                candidate_functions,
                &functions,
                &depths,
                &mut stack,
            ) {
                depths[index] = depth;
                if depth >= MAX_MOVE_DEPTH {
                    any_too_deep = true;
                }
                stack.pop();
            }
        }
    }
    if !any_too_deep {
        return candidates;
    }
    candidates
        .into_iter()
        .zip(depths)
        .filter_map(|(candidate, depth)| {
            (depth == DEPTH_UNCOMPUTED || depth < MAX_MOVE_DEPTH).then_some(candidate)
        })
        .collect()
}

/// The number of functions that enclose the use of `candidate` when the
/// candidates that hold it move, or `None` after pushing the candidates whose
/// depth must be found first onto `stack`. A candidate whose depth is being
/// found does not count.
fn use_depth(
    semantic: &Semantic<'_>,
    candidate: &Candidate,
    candidate_functions: &IdSet<NodeId>,
    functions: &FxHashMap<NodeId, Holders>,
    depths: &[u32],
    stack: &mut Vec<usize>,
) -> Option<u32> {
    let mut depth = 0;
    let mut scope = Some(semantic.reference(candidate.use_id).scope);
    while let Some(id) = scope {
        let data = semantic.scope(id);
        if data.kind == ScopeKind::Function {
            if candidate_functions.contains(data.node)
                && let Some(holders) = functions.get(&data.node)
            {
                let holders = holders.as_slice();
                let before = stack.len();
                for &holder in holders {
                    if depths[holder] == DEPTH_UNCOMPUTED {
                        stack.push(holder);
                    }
                }
                if stack.len() > before {
                    return None;
                }
                if let Some(outer) = holders
                    .iter()
                    .map(|&holder| depths[holder])
                    .filter(|&outer| outer < MAX_MOVE_DEPTH)
                    .max()
                {
                    return Some(depth + 1 + outer);
                }
            }
            depth += 1;
        }
        scope = data.parent;
    }
    Some(depth)
}

/// Loop statements, which can run a use more than once. Their extents are
/// either nested or disjoint.
#[derive(Default)]
struct Loops {
    /// Extents, by start, with an enclosing loop before the loops it holds.
    extents: Vec<Extent>,
    /// The index of the innermost loop that holds each loop.
    parents: Vec<Option<usize>>,
}

impl Loops {
    fn new(loops: &[Extent]) -> Self {
        let mut extents = loops.to_vec();
        extents.sort_unstable_by_key(|extent| (extent.start, std::cmp::Reverse(extent.end)));
        let mut parents = Vec::with_capacity(extents.len());
        let mut open: Vec<usize> = Vec::new();
        for (index, extent) in extents.iter().enumerate() {
            while open
                .last()
                .is_some_and(|&last| !extents[last].contains(*extent))
            {
                open.pop();
            }
            parents.push(open.last().copied());
            open.push(index);
        }
        Self { extents, parents }
    }

    /// Whether a loop inside `outer`, other than `outer`, holds `inner`.
    fn holds(&self, outer: Extent, inner: Extent) -> bool {
        // Every loop that holds `inner` holds the last loop that starts
        // before it.
        let mut current = self
            .extents
            .partition_point(|extent| extent.start <= inner.start)
            .checked_sub(1);
        while let Some(index) = current {
            let extent = self.extents[index];
            if !outer.contains(extent) || extent == outer {
                return false;
            }
            if extent.contains(inner) {
                return true;
            }
            current = self.parents[index];
        }
        false
    }
}

/// A function that may move to its only reference.
struct Candidate {
    symbol: SymbolId,
    /// The function or arrow expression that moves.
    function: Expr,
    /// The node that declares the binding.
    binding: NodeId,
    /// The extent of the declarator that holds the function, if any.
    declarator: Option<Extent>,
    /// The binding whose only use initializes this binding, when this
    /// binding is an alias of the function that it names.
    source: Option<SymbolId>,
    /// The scope of the declaration.
    scope: ScopeId,
    /// The extent of the function.
    extent: Extent,
    /// The only reference.
    use_id: ReferenceId,
    /// The extent of the only reference.
    use_extent: Extent,
    /// Scopes between the reference and the declaration, innermost first,
    /// then the scopes that the function leaves, such as a block that holds
    /// a `var` declarator.
    between: Vec<ScopeId>,
    /// Whether one of `between` is a class.
    crosses_class: bool,
    /// Whether the function contains a private name.
    private: bool,
    /// Whether the function is an arrow function with a name printed as
    /// `await` in its parameters.
    await_params: bool,
}

fn eligible_candidate_function(semantic: &Semantic<'_>, candidate: &Candidate) -> Option<Expr> {
    let declarator = candidate.declarator?;
    let nested = candidate.between.iter().any(|&scope| {
        matches!(
            semantic.scope(scope).kind,
            ScopeKind::Function
                | ScopeKind::FunctionBody
                | ScopeKind::Class
                | ScopeKind::StaticBlock
        )
    });
    (declarator.end <= candidate.use_extent.start && !nested).then_some(candidate.function)
}

/// Whether `symbol` is a local binding that is declared once and may name
/// a function.
fn may_name_function(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    declarations: &Declarations,
    symbol: SymbolId,
    symbol_data: Symbol,
) -> bool {
    let semantic = context.semantic;
    let flags = symbol_data.flags;
    // `arguments` can also name the arguments object, and a value in place
    // of `__proto__` in `{ __proto__ }` sets the prototype.
    if !flags.intersects(
        SymbolFlags::FUNCTION
            | SymbolFlags::FUNCTION_SCOPED_VAR
            | SymbolFlags::BLOCK_SCOPED_VAR
            | SymbolFlags::CONST_VAR,
    ) || !context.in_function.contains(symbol)
        || semantic.uses(symbol).is_empty()
        || semantic.declarations(symbol).len() != 1
        || (symbol_data.name.len() == 9
            && matches!(
                ast.get_wtf8(symbol_data.name).as_bytes(),
                b"arguments" | b"__proto__"
            ))
    {
        return false;
    }
    let declaration = semantic.declaration(symbol_data.declaration);
    if flags.contains(SymbolFlags::FUNCTION) {
        declarations.function(symbol, declaration.node).is_some()
    } else if declarations.is_function_var(symbol) {
        declarations.statement(symbol, declaration.node).is_some()
    } else {
        declarations
            .statement(symbol, declaration.node)
            .and_then(|declarator| declarator.init)
            .is_some_and(|init| {
                matches!(
                    ast.expr_data(folded(ast, context, init)),
                    ExprData::Function(_)
                        | ExprData::ArrowFunctionExpression(_)
                        | ExprData::IdentifierReference(_)
                )
            })
    }
}

/// The annotations that mark a call as pure, as the code generator
/// recognizes them.
const PURE_ANNOTATIONS: [&[u8]; 4] = [
    b"@__PURE__",
    b"#__PURE__",
    b"@__NO_SIDE_EFFECTS__",
    b"#__NO_SIDE_EFFECTS__",
];

/// Whether a `/*@__NOINLINE__*/` or `/*#__NOINLINE__*/` comment comes
/// right before `span`, the span of a call, also before parentheses that
/// hold only the call, as in `/* #__NOINLINE__ */ (f())`.
pub(super) fn noinline(ast: &Ast<'_>, span: Span) -> bool {
    annotated_expression(ast, span, &[b"@__NOINLINE__", b"#__NOINLINE__"])
}

/// Moves the `/* #__PURE__ */` annotations of calls to the call nodes, and
/// removes the annotations that no longer come right before a call or a
/// `new` expression, because compression removed the expression that they
/// annotated. The code generator prints a comment before the first node
/// that starts after it, so a comment would mark other code as pure when
/// compression moved its call, as in `!a ? /* #__PURE__ */ f() : g()` to
/// `a ? g() : f()`, or removed the parentheses around it, as in
/// `(/* #__PURE__ */ f()).g()`. The code generator prints the annotation of
/// a call node before the call, in parentheses when needed. A `new`
/// expression has no such mark, so its annotation is removed too.
pub(super) fn drop_stale_annotations(ast: &mut Ast<'_>) {
    let source = ast.source().as_bytes();
    let is_pure = |comment: &swc_next_ecma_ast::Comment| {
        comment.kind == CommentKind::Block
            && matches!(
                ast.get_utf8(comment.value(source)).as_bytes().trim_ascii(),
                b"@__PURE__" | b"#__PURE__"
            )
    };
    if !ast.comments().iter().any(is_pure) {
        return;
    }
    let mut calls = Calls {
        ast,
        calls: FxHashMap::default(),
        chained: FxHashSet::default(),
    };
    calls.visit_program(ast.root_program());
    let calls = calls.calls;
    let mut marked = Vec::new();
    // An annotation applies to the first code after it, past white space
    // and the comments that follow it.
    let comments = ast.comments();
    let mut kept = vec![true; comments.len()];
    // The start of the next comment, and the code that it applies to.
    let mut next: Option<(u32, u32)> = None;
    for index in (0..comments.len()).rev() {
        let comment = comments[index];
        let rest = &source[comment.span.end as usize..];
        let first = comment.span.end
            + rest
                .iter()
                .position(|byte| !byte.is_ascii_whitespace())
                .unwrap_or(rest.len()) as u32;
        let applies_to = match next {
            Some((start, applies_to)) if start == first => applies_to,
            _ => first,
        };
        next = Some((comment.span.start, applies_to));
        if !is_pure(&comment) {
            continue;
        }
        // An annotation before parentheses, as in `/* #__PURE__ */ (f())`,
        // applies to the call in them.
        let rest = &source[applies_to as usize..];
        let parenthesized = applies_to
            + rest
                .iter()
                .position(|byte| *byte != b'(' && !byte.is_ascii_whitespace())
                .unwrap_or(rest.len()) as u32;
        kept[index] = false;
        if let Some(call) = [applies_to, parenthesized]
            .into_iter()
            .find_map(|start| calls.get(&start))
        {
            marked.push(*call);
        }
    }
    let mut retained = ArenaVec::new_in(ast.allocator());
    for (comment, kept) in comments.iter().zip(kept) {
        if kept {
            retained.push(*comment);
        }
    }
    ast.set_attached_comments(retained);
    for call in marked {
        call.set_pure(ast, true);
    }
}

/// Collects the outermost call that starts at each position in a tree.
struct Calls<'a, 'b> {
    ast: &'b Ast<'a>,
    calls: FxHashMap<u32, CallExpression>,
    /// Calls in the middle of an optional chain, as `a?.b()` in
    /// `a?.b().c`, found before they are entered. The parentheses that the
    /// code generator prints around a marked call would end the chain.
    chained: FxHashSet<NodeId>,
}

impl<'a> Visit<'a> for Calls<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn enter_node(&mut self, node: NodeKindData) {
        let ast = self.ast;
        match node {
            NodeKindData::ChainExpression(chain) => {
                let mut expr = chain.expression(ast);
                loop {
                    expr = match ast.expr_data(expr) {
                        ExprData::MemberExpression(member) => member.object(ast),
                        ExprData::CallExpression(call) => call.callee(ast),
                        _ => break,
                    };
                    if let ExprData::CallExpression(call) = ast.expr_data(expr) {
                        self.chained.insert(call.node_id());
                    }
                }
            }
            // A call is entered before the calls in its callee.
            NodeKindData::CallExpression(call) if !self.chained.contains(&call.node_id()) => {
                self.calls
                    .entry(ast.span(call.node_id()).start)
                    .or_insert(call);
            }
            _ => {}
        }
    }
}

/// Whether a `/* @__PURE__ */` or `/* #__PURE__ */` annotation comes right
/// before `span`, the span of a call or a `new` expression, also before
/// parentheses that hold only the expression, as in `/* #__PURE__ */ (f())`,
/// as terser and the code generator recognize it.
pub(super) fn pure_annotation(ast: &Ast<'_>, span: Span) -> bool {
    annotated_expression(ast, span, &[b"@__PURE__", b"#__PURE__"])
}

fn annotated_expression(ast: &Ast<'_>, span: Span, annotations: &[&[u8]]) -> bool {
    if ast.comments().is_empty() {
        return false;
    }
    if annotated_before(ast, span.start, annotations) {
        return true;
    }
    let source = ast.source().as_bytes();
    // In `/* #__PURE__ */ (f(), g)()`, the annotation is for the outer call.
    let closed = source[span.end as usize..]
        .iter()
        .find(|byte| !byte.is_ascii_whitespace())
        == Some(&b')');
    if !closed {
        return false;
    }
    let before = source[..span.start as usize]
        .iter()
        .rposition(|byte| *byte != b'(' && !byte.is_ascii_whitespace())
        .map_or(0, |index| index as u32 + 1);
    before < span.start && annotated_before(ast, before, annotations)
}

/// Whether a block comment with one of `annotations` comes right before
/// `start`, with only whitespace and other comments between them.
pub(super) fn annotated_before(ast: &Ast<'_>, start: u32, annotations: &[&[u8]]) -> bool {
    let comments = ast.comments();
    if comments.is_empty() {
        return false;
    }
    let source = ast.source().as_bytes();
    let before = comments.partition_point(|comment| comment.span.end <= start);
    let mut end = start;
    for comment in comments[..before].iter().rev() {
        if !source[comment.span.end as usize..end as usize]
            .iter()
            .all(u8::is_ascii_whitespace)
        {
            return false;
        }
        let value = ast.get_utf8(comment.value(source));
        if comment.kind == CommentKind::Block
            && annotations.contains(&value.as_bytes().trim_ascii())
        {
            return true;
        }
        end = comment.span.start;
    }
    false
}

/// Whether a binding names a function that may move to its use.
enum Found {
    Candidate(Candidate),
    /// The use is a call annotated with `/*@__NOINLINE__*/`, so the
    /// function does not move, also not to the initializer of an alias.
    Kept(Expr),
    Never,
    /// The use, which is in a nested function or class.
    Nested(NodeId),
    /// The binding is an alias of a function whose binding has more than
    /// one use left.
    NotYet,
}

/// The candidate for the function that `symbol` names, if `use_id` is its
/// only use outside removed code, and every check that does not depend on
/// other moves passes.
#[expect(clippy::too_many_arguments)]
fn candidate(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    declarations: &Declarations,
    loops: &Loops,
    await_slot: &mut Option<Option<usize>>,
    live: &dyn Fn(SymbolId) -> LiveUses,
    symbol: SymbolId,
    use_id: ReferenceId,
) -> Found {
    let semantic = context.semantic;
    let declaration = semantic.declaration(semantic.symbol(symbol).declaration);
    let reference = semantic.reference(use_id);
    if reference.resolution() != NameResolution::Resolved(symbol)
        || !reference.flags.is_read_only()
        || ast.node_kind(reference.node) != NodeKind::IdentifierReference
    {
        return Found::Never;
    }
    let (function, declarator, source) =
        match function_of(ast, context, declarations, live, symbol, 0) {
            Ok(found) => found,
            Err(found) => return found,
        };
    let extent = context.order.extent(function.node_id());
    let use_extent = context.order.extent(reference.node);
    // A recursive call keeps the function's name.
    if extent.contains(use_extent) {
        return Found::Never;
    }
    if declarations.noinline.contains(reference.node) {
        return Found::Kept(function);
    }
    // The code generator prints each comment before the first node that
    // starts after it, so a `/* #__PURE__ */` or `/* #__NO_SIDE_EFFECTS__ */`
    // annotation in the removed declaration, or right before it, would print
    // in front of the statement of the use and could mark another call as
    // pure.
    if !ast.comments().is_empty() {
        let (removed, start) = match declarator {
            Some(declarator) => (
                ast.span(declarator.node.node_id()),
                ast.span(declarator.holder.node_id()).start,
            ),
            None => {
                let span = ast.span(function.node_id());
                (span, span.start)
            }
        };
        if has_annotation(ast, removed) || annotated_before(ast, start, &PURE_ANNOTATIONS) {
            return Found::Never;
        }
    }
    let callee = declarations.callees.contains(reference.node);
    let arrow = matches!(
        ast.expr_data(function),
        ExprData::ArrowFunctionExpression(_)
    );
    // An arrow function shares `this`, `arguments`, and `super` with the
    // enclosing function. A function used as a value must stay in a
    // function that creates it once, and so must a called function that can
    // see its own identity through its name or `arguments.callee`.
    let boundary =
        if callee && !arrow && !exposes_identity(ast, semantic, context.own_arguments, function) {
            Boundary::Any
        } else if callee && !arrow {
            Boundary::None
        } else if callee {
            Boundary::Arrow
        } else {
            Boundary::None
        };
    let Some(mut between) =
        scopes_between(ast, semantic, reference.scope, declaration.scope, boundary)
    else {
        return Found::Nested(reference.node);
    };
    // `await` in the parameters of an arrow function is an operator when the
    // enclosing function is async.
    let await_params = match ast.expr_data(function) {
        ExprData::ArrowFunctionExpression(arrow) => {
            let formal = arrow.params(ast);
            if formal.items(ast).is_empty() && formal.rest(ast).is_none() {
                false
            } else {
                let slot = *await_slot.get_or_insert_with(|| {
                    context
                        .renames
                        .names
                        .iter()
                        .position(|&name| name.len() == 5 && ast.get_utf8(name) == "await")
                });
                has_await_name(ast, context, formal, slot)
            }
        }
        _ => false,
    };
    if await_params && awaits_at(ast, context, &between, use_extent, &|_| false) {
        return Found::Never;
    }
    scopes_left(
        semantic,
        function,
        reference.scope,
        declaration.scope,
        &mut between,
    );
    // A private name resolves to the innermost class that declares it, so
    // the function must not move into another class.
    let crosses_class = between
        .iter()
        .any(|&scope| semantic.scope(scope).kind == ScopeKind::Class);
    let private = declarations.has_private_name(extent);
    if crosses_class && private {
        return Found::Never;
    }
    // `delete f` is false for a binding, and true for a function.
    if !callee && declarations.deleted.contains(reference.node) {
        return Found::Never;
    }
    // A use in a loop would create a function object, and use it as a
    // value, each time it runs.
    let declaration_scope = semantic.scope(declaration.scope).node;
    if loops.holds(context.order.extent(declaration_scope), use_extent) {
        return Found::Never;
    }
    // The function would become strict code.
    let own_scope = semantic.scope_of(function.node_id());
    if semantic.scope(reference.scope).flags.strict
        && !own_scope.is_some_and(|scope| semantic.scope(scope).flags.strict)
    {
        return Found::Never;
    }
    Found::Candidate(Candidate {
        symbol,
        function,
        binding: declaration.node,
        declarator: declarator.map(|declarator| declarator.extent),
        source,
        scope: declaration.scope,
        extent,
        use_id,
        use_extent,
        between,
        crosses_class,
        private,
        await_params,
    })
}

/// Whether a function reads its own name, as a named function expression,
/// or can read `arguments.callee` outside strict code, or is a generator,
/// whose iterators inherit from its `prototype`. Each function object that a
/// moved function creates is then observable.
fn exposes_identity(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    own_arguments: &IdSet<NodeId>,
    function: Expr,
) -> bool {
    let ExprData::Function(function) = ast.expr_data(function) else {
        return false;
    };
    let named = function.function_type(ast) == FunctionType::FunctionExpression
        && function.id(ast).is_some_and(|binding| {
            semantic
                .symbol_of(binding.node_id())
                .is_none_or(|symbol| !semantic.uses(symbol).is_empty())
        });
    let strict = semantic
        .scope_of(function.node_id())
        .is_some_and(|scope| semantic.scope(scope).flags.strict);
    named || function.generator(ast) || !strict && own_arguments.contains(function.node_id())
}

/// Whether any reference or binding inside `formal` is printed as `await`.
fn has_await_name(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    formal: FormalParameters,
    await_slot: Option<usize>,
) -> bool {
    let mut finder = AwaitNameFinder {
        ast,
        semantic: context.semantic,
        renames: context.renames,
        await_slot,
        found: false,
    };
    formal.visit_with(&mut finder);
    finder.found
}

struct AwaitNameFinder<'a, 'b> {
    ast: &'b Ast<'a>,
    semantic: &'b Semantic<'a>,
    renames: &'b Renames,
    await_slot: Option<usize>,
    found: bool,
}

impl AwaitNameFinder<'_, '_> {
    #[inline]
    fn check_reference(&mut self, node: NodeId) {
        if self.found {
            return;
        }
        let Some(ref_id) = self.semantic.reference_of(node) else {
            return;
        };
        let reference = self.semantic.reference(ref_id);
        let is_await = match self.await_slot {
            None => {
                reference.name.len() == 5
                    && self.ast.get_utf8(reference.name).as_bytes() == b"await"
                    && match reference.resolution() {
                        NameResolution::Resolved(symbol) => {
                            self.renames.symbol_slot(symbol).is_none()
                        }
                        _ => true,
                    }
            }
            Some(slot) => match reference.resolution() {
                NameResolution::Resolved(symbol) => match self.renames.symbol_slot(symbol) {
                    Some(node_slot) => node_slot == slot,
                    None => {
                        reference.name.len() == 5
                            && self.ast.get_utf8(reference.name).as_bytes() == b"await"
                    }
                },
                _ => {
                    reference.name.len() == 5
                        && self.ast.get_utf8(reference.name).as_bytes() == b"await"
                }
            },
        };
        if is_await {
            self.found = true;
        }
    }
}

impl<'a> Visit<'a> for AwaitNameFinder<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    #[inline]
    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    #[inline]
    fn visit_expr(&mut self, node: Expr) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_stmt(&mut self, node: Stmt) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_binding_pattern(&mut self, node: BindingPattern) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        self.check_reference(node.node_id());
    }

    #[inline]
    fn visit_jsx_identifier(&mut self, node: JsxIdentifier) {
        self.check_reference(node.node_id());
    }

    #[inline]
    fn visit_binding_identifier(&mut self, node: BindingIdentifier) {
        if self.found {
            return;
        }
        let Some(symbol) = self.semantic.symbol_of(node.node_id()) else {
            return;
        };
        let sym_slot = self.renames.symbol_slot(symbol);
        let symbol_data = self.semantic.symbol(symbol);
        let is_await = match self.await_slot {
            None => {
                sym_slot.is_none()
                    && symbol_data.name.len() == 5
                    && self.ast.get_wtf8(symbol_data.name).as_bytes() == b"await"
            }
            Some(slot) => match sym_slot {
                Some(sym_slot) => sym_slot == slot,
                None => {
                    symbol_data.name.len() == 5
                        && self.ast.get_wtf8(symbol_data.name).as_bytes() == b"await"
                }
            },
        };
        if is_await {
            self.found = true;
        }
    }
}

/// The function that `symbol` names, the declarator that holds it, and the
/// binding whose only use initializes `symbol` when `symbol` is
/// an alias.
fn function_of(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    declarations: &Declarations,
    live: &dyn Fn(SymbolId) -> LiveUses,
    symbol: SymbolId,
    depth: u32,
) -> Result<(Expr, Option<Declarator>, Option<SymbolId>), Found> {
    let semantic = context.semantic;
    let symbol_data = semantic.symbol(symbol);
    let flags = symbol_data.flags;
    let declaration = semantic.declaration(symbol_data.declaration);
    let scope = declaration.scope;
    if flags.contains(SymbolFlags::FUNCTION) {
        if flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION) {
            return Err(Found::Never);
        }
        let function = declarations
            .function(symbol, declaration.node)
            .ok_or(Found::Never)?;
        // A function in a block can also bind a name in the function scope.
        // The name of a function that is the body of an `if` is declared in
        // the function's own scope. Like unused declarations, only functions
        // of a function's own scope are removed.
        let scope = semantic.scope(scope);
        if scope.kind != ScopeKind::Function || scope.node == function.node_id() {
            return Err(Found::Never);
        }
        return Ok((Expr::Function(function), None, None));
    }
    let declarator = declarations
        .statement(symbol, declaration.node)
        .ok_or(Found::Never)?;
    let init = declarator.init.ok_or(Found::Never)?;
    // An anonymous function takes its name from the binding, which it loses
    // when it moves.
    if crate::mangle::takes_name(ast, init, context.options.keep_fn_names, false) {
        return Err(Found::Never);
    }
    let init = folded(ast, context, init);
    // The declarator must run before every statement that follows it. A
    // `var` declaration can join the top level when a branch is decided.
    let holder = declarator.holder.node_id();
    let dominates = match declarator.kind {
        VariableKind::Var if !declarations.top_level.contains(holder) => {
            return Err(if declarations.joinable(holder) {
                Found::NotYet
            } else {
                Found::Never
            });
        }
        VariableKind::Var => true,
        // A `case` can jump past the declaration.
        VariableKind::Let | VariableKind::Const => {
            ast.node_kind(semantic.scope(scope).node) != NodeKind::SwitchStatement
                && !declarations.blocks_function(ast, semantic.symbol(symbol).name)
        }
        _ => false,
    };
    if !dominates {
        return Err(Found::Never);
    }
    let declarator = Some(declarator);
    match ast.expr_data(init) {
        ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => {
            Ok((init, declarator, None))
        }
        // An alias of a function whose only use is this initializer.
        ExprData::IdentifierReference(_) if depth < 8 => {
            let reference = semantic.reference_of(init.node_id()).ok_or(Found::Never)?;
            let NameResolution::Resolved(source) = semantic.reference(reference).resolution()
            else {
                return Err(Found::Never);
            };
            if !declarations.could_name_function(source) {
                return Err(Found::Never);
            }
            match live(source) {
                LiveUses::One(id) if id == reference => {}
                LiveUses::Many => return Err(Found::NotYet),
                _ => return Err(Found::Never),
            }
            let (function, ..) = function_of(ast, context, declarations, live, source, depth + 1)?;
            Ok((function, declarator, Some(source)))
        }
        _ => Err(Found::Never),
    }
}

/// The branch of `expr` that the traversal keeps, for logical and
/// conditional expressions whose tests are constant, as in
/// `undefined && a || function(){}`. The removed parts are constants
/// without side effects.
pub(super) fn folded(ast: &Ast<'_>, context: &Context<'_, '_>, expr: Expr) -> Expr {
    let expr = skip_parentheses(ast, expr);
    if !context.options.dead_code {
        return expr;
    }
    let constant = |expr: Expr| {
        Value::of(ast, expr).or_else(|| {
            let id = expr.node_id();
            context
                .globals_set
                .contains(id)
                .then(|| context.globals.get(&id))
                .flatten()
                .map(|constant| constant.value(ast))
        })
    };
    match ast.expr_data(expr) {
        ExprData::LogicalExpression(logical) => {
            let left = folded(ast, context, logical.left(ast));
            let Some(value) = constant(left) else {
                return expr;
            };
            match keeps_left(logical.operator(ast), value) {
                Some(true) => left,
                Some(false) => folded(ast, context, logical.right(ast)),
                None => expr,
            }
        }
        ExprData::ConditionalExpression(conditional) => {
            let test = folded(ast, context, conditional.test(ast));
            match constant(test).and_then(Value::to_boolean) {
                Some(true) => folded(ast, context, conditional.consequent(ast)),
                Some(false) => folded(ast, context, conditional.alternate(ast)),
                None => expr,
            }
        }
        _ => expr,
    }
}

/// Function boundaries that a move may cross.
#[derive(Clone, Copy, PartialEq)]
enum Boundary {
    /// Any function, method, class, or static block.
    Any,
    /// Arrow functions.
    Arrow,
    /// None.
    None,
}

/// Whether `await` is an operator at a use in the innermost of the
/// `between` scopes, if a function among them decides it. The parameters of
/// an arrow function take the context of the enclosing function, and
/// `moved` tells whether an arrow function, by node, moves to where `await`
/// is an operator, so that its parameters do too.
fn awaits_at(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    between: &[ScopeId],
    use_extent: Extent,
    moved: &dyn Fn(NodeId) -> bool,
) -> bool {
    let semantic = context.semantic;
    for &scope in between {
        let scope = semantic.scope(scope);
        if scope.kind != ScopeKind::Function {
            continue;
        }
        match ast.kind_data(scope.node) {
            NodeKindData::ArrowFunctionExpression(arrow) => {
                if arrow.r#async(ast) {
                    return true;
                }
                if !context
                    .order
                    .extent(arrow.params(ast).node_id())
                    .contains(use_extent)
                {
                    return false;
                }
                if moved(scope.node) {
                    return true;
                }
            }
            NodeKindData::Function(function) => return function.r#async(ast),
            _ => return false,
        }
    }
    false
}

/// The scopes from `inner` up to `outer`, excluding `outer`, or `None` when
/// a scope is a boundary that the move may not cross.
fn scopes_between(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    inner: ScopeId,
    outer: ScopeId,
    boundary: Boundary,
) -> Option<Vec<ScopeId>> {
    let mut scopes = Vec::new();
    let mut current = inner;
    while current != outer {
        let scope = semantic.scope(current);
        let allowed = match scope.kind {
            ScopeKind::Block => true,
            ScopeKind::Function | ScopeKind::FunctionBody => match boundary {
                Boundary::Any => true,
                Boundary::Arrow => {
                    let function = match scope.kind {
                        ScopeKind::FunctionBody => semantic.scope(scope.parent?).node,
                        _ => scope.node,
                    };
                    ast.node_kind(function) == NodeKind::ArrowFunctionExpression
                }
                Boundary::None => false,
            },
            ScopeKind::Class | ScopeKind::StaticBlock => boundary == Boundary::Any,
            _ => false,
        };
        if !allowed {
            return None;
        }
        scopes.push(current);
        current = scope.parent?;
    }
    Some(scopes)
}

/// Adds to `scopes` the scopes that hold `function` but not the scope
/// `use_scope`, innermost first. A function that moves to the use leaves
/// them, so it can no longer read their bindings. A `var` declarator in a
/// block that declares `let`, `const`, or `class` holds a function in such
/// a scope.
fn scopes_left(
    semantic: &Semantic<'_>,
    function: Expr,
    use_scope: ScopeId,
    declaration_scope: ScopeId,
    scopes: &mut Vec<ScopeId>,
) {
    let Some(own) = semantic.scope_of(function.node_id()) else {
        return;
    };
    let mut current = semantic.scope(own).parent;
    while let Some(scope) = current {
        if scope == use_scope || scope == declaration_scope {
            return;
        }
        let mut outer = Some(use_scope);
        while let Some(id) = outer
            && id != scope
        {
            outer = semantic.scope(id).parent;
        }
        if outer.is_some() {
            return;
        }
        scopes.push(scope);
        current = semantic.scope(scope).parent;
    }
}

const UNBUILT_SCOPE: u32 = u32::MAX - 1;
const EMPTY_SCOPE: u32 = u32::MAX;
const SMALL_SCOPE_LIMIT: usize = 16;

/// Reusable state across repeated `MovedFunctions::decide` calls within one
/// `Reduction::build`.
#[derive(Default)]
pub(super) struct MoveDecisionState<'a> {
    shadow_ctx: Option<Box<ShadowContext<'a>>>,
    candidates_len: usize,
    kept_count: usize,
    valid: bool,
    still_shadowed: bool,
    shadowed: Vec<Option<Shadow>>,
    can_move: Vec<Option<bool>>,
    moving: Vec<usize>,
    moved: IdSet<SymbolId>,
    aliases: Vec<usize>,
    leaving: IdSet<SymbolId>,
    replaced_uses: IdSet<ReferenceId>,
    leaving_count: usize,
}

/// Symbols bound to a single printed name in one scope.
enum ScopeBindings {
    One(SymbolId),
    Many(Vec<SymbolId>),
}

impl ScopeBindings {
    fn push(&mut self, symbol: SymbolId) {
        match self {
            Self::One(first) => *self = Self::Many(vec![*first, symbol]),
            Self::Many(list) => list.push(symbol),
        }
    }

    fn find_live(&self, removed: &dyn Fn(SymbolId) -> bool) -> Option<SymbolId> {
        match self {
            Self::One(symbol) => (!removed(*symbol)).then_some(*symbol),
            Self::Many(list) => list.iter().copied().find(|&symbol| !removed(symbol)),
        }
    }
}

/// Bindings whose printed name is not in `renames.names`.
enum UnslottedBindings<'a> {
    Empty,
    One(&'a [u8], ScopeBindings),
    Map(FxHashMap<&'a [u8], ScopeBindings>),
}

/// Lazily built reverse lookup from mangled name bytes to slot index.
struct RenameLookup<'a> {
    len_mask: u64,
    map: FxHashMap<&'a [u8], u32>,
}

impl<'a> RenameLookup<'a> {
    fn new<'ast: 'a>(ast: &Ast<'ast>, renames: &Renames) -> Self {
        let mut map = FxHashMap::with_capacity_and_hasher(renames.names.len(), Default::default());
        let mut len_mask = 0u64;
        for (slot, &name) in renames.names.iter().enumerate() {
            let bytes = ast.get_utf8(name).as_bytes();
            len_mask |= 1u64 << bytes.len().min(63);
            map.insert(bytes, slot as u32);
        }
        Self { len_mask, map }
    }
}

struct ScopeEntry<'a> {
    /// Bitmask of bound slots `< 128`.
    slot_mask: [u64; 2],
    /// Bitmask of printed-name lengths for all bindings in this scope.
    len_mask: u64,
    /// Bitmask of printed-name lengths for unslotted bindings only.
    unslotted_len_mask: u64,
    /// Range `slot_start..slot_start + slot_len` inside `ScopeCache::slots`.
    /// Slices longer than `SMALL_SCOPE_LIMIT` are sorted by slot.
    slot_start: u32,
    slot_len: u32,
    has_high_slot: bool,
    unslotted: UnslottedBindings<'a>,
}

impl<'a> ScopeEntry<'a> {
    #[inline]
    fn may_contain_slot(&self, slot: u32) -> bool {
        if slot < 128 {
            self.slot_mask[(slot >> 6) as usize] & (1u64 << (slot & 63)) != 0
        } else {
            self.has_high_slot
        }
    }

    fn find_live_slot(
        &self,
        slots: &[(u32, SymbolId)],
        slot: u32,
        removed: &dyn Fn(SymbolId) -> bool,
    ) -> Option<SymbolId> {
        if !self.may_contain_slot(slot) {
            return None;
        }
        let start = self.slot_start as usize;
        let len = self.slot_len as usize;
        let slice = &slots[start..start + len];
        if len <= SMALL_SCOPE_LIMIT {
            slice
                .iter()
                .find_map(|&(s, symbol)| (s == slot && !removed(symbol)).then_some(symbol))
        } else {
            let pos = slice.partition_point(|&(s, _)| s < slot);
            slice[pos..]
                .iter()
                .take_while(|&&(s, _)| s == slot)
                .find_map(|&(_, symbol)| (!removed(symbol)).then_some(symbol))
        }
    }

    fn find_live_unslotted(
        &self,
        name: &[u8],
        removed: &dyn Fn(SymbolId) -> bool,
    ) -> Option<SymbolId> {
        match &self.unslotted {
            UnslottedBindings::Empty => None,
            UnslottedBindings::One(key, bindings) => (*key == name)
                .then(|| bindings.find_live(removed))
                .flatten(),
            UnslottedBindings::Map(map) => map.get(name)?.find_live(removed),
        }
    }
}

/// Lazily built cache of printed-name bindings for scopes traversed during
/// shadow analysis, reused across candidates, rounds, and repeated `decide`
/// calls.
struct ScopeCache<'a> {
    /// Indexed by `ScopeId::index()`: `UNBUILT_SCOPE`, `EMPTY_SCOPE`, or an
    /// index into `entries`.
    index: Vec<u32>,
    entries: Vec<ScopeEntry<'a>>,
    /// Flat arena of `(slot, symbol)` pairs for slotted bindings.
    slots: Vec<(u32, SymbolId)>,
    /// Lazily built reverse lookup from mangled name bytes to slot index,
    /// populated only when an uncertain unrenamed reference can collide with a
    /// mangled name.
    name_to_slot: Option<Box<RenameLookup<'a>>>,
}

impl<'a> ScopeCache<'a> {
    fn new(scope_count: usize) -> Self {
        Self {
            index: if scope_count == 0 {
                Vec::new()
            } else {
                vec![UNBUILT_SCOPE; scope_count]
            },
            entries: Vec::new(),
            slots: Vec::new(),
            name_to_slot: None,
        }
    }

    fn get_or_insert<'ast: 'a>(
        &mut self,
        ast: &Ast<'ast>,
        semantic: &Semantic<'_>,
        renames: &'a Renames,
        scope: ScopeId,
    ) -> Option<u32> {
        let idx = scope.index();
        if idx >= self.index.len() {
            self.index.resize(idx + 1, UNBUILT_SCOPE);
        }
        let slot = self.index[idx];
        if slot != UNBUILT_SCOPE {
            return (slot != EMPTY_SCOPE).then_some(slot);
        }
        if let Some(mangled) = renames.mangled_scope_slots(scope) {
            if mangled.is_empty() {
                self.index[idx] = EMPTY_SCOPE;
                return None;
            }
            return Some(self.insert_from_mangled_slice(renames, idx, mangled));
        }
        self.insert_from_bindings(ast, semantic, renames, scope, idx)
    }

    fn insert_from_mangled_slice(
        &mut self,
        renames: &'a Renames,
        idx: usize,
        mangled: &[(u32, SymbolId)],
    ) -> u32 {
        let mut slot_mask = [0u64; 2];
        let mut has_high_slot = false;
        let mut len_mask = 0u64;
        let slot_start = self.slots.len();
        self.slots.extend_from_slice(mangled);
        for &(slot, _) in mangled {
            if slot < 128 {
                slot_mask[(slot >> 6) as usize] |= 1u64 << (slot & 63);
            } else {
                has_high_slot = true;
            }
            len_mask |= 1u64 << renames.names[slot as usize].len().min(63);
        }
        let slot_len = mangled.len();
        if slot_len > SMALL_SCOPE_LIMIT {
            self.slots[slot_start..].sort_unstable_by_key(|&(slot, _)| slot);
        }
        let entry_idx = self.entries.len() as u32;
        self.entries.push(ScopeEntry {
            slot_mask,
            len_mask,
            unslotted_len_mask: 0,
            slot_start: slot_start as u32,
            slot_len: slot_len as u32,
            has_high_slot,
            unslotted: UnslottedBindings::Empty,
        });
        self.index[idx] = entry_idx;
        entry_idx
    }

    #[cold]
    fn insert_from_bindings<'ast: 'a>(
        &mut self,
        ast: &Ast<'ast>,
        semantic: &Semantic<'_>,
        renames: &'a Renames,
        scope: ScopeId,
        idx: usize,
    ) -> Option<u32> {
        // The name of a function expression is bound in the function's scope,
        // but a parameter or a declaration with the same name hides it from
        // `bindings`.
        let scope_data = semantic.scope(scope);
        let own_name = if scope_data.kind == ScopeKind::Function
            && let NodeKindData::Function(function) = ast.kind_data(scope_data.node)
        {
            function
                .id(ast)
                .and_then(|binding| semantic.symbol_of(binding.node_id()))
                .filter(|&symbol| semantic.scope_of_symbol(symbol) == scope)
        } else {
            None
        };
        let mut slot_mask = [0u64; 2];
        let mut has_high_slot = false;
        let mut len_mask = 0u64;
        let mut unslotted_len_mask = 0u64;
        let slot_start = self.slots.len();
        let mut unslotted_single: Option<(&'a [u8], ScopeBindings)> = None;
        let mut unslotted_map: Option<FxHashMap<&'a [u8], ScopeBindings>> = None;
        for symbol in semantic.bindings(scope).chain(own_name) {
            if let Some(slot) = renames.symbol_slot(symbol) {
                let slot = slot as u32;
                if slot < 128 {
                    slot_mask[(slot >> 6) as usize] |= 1u64 << (slot & 63);
                } else {
                    has_high_slot = true;
                }
                len_mask |= 1u64 << renames.names[slot as usize].len().min(63);
                self.slots.push((slot, symbol));
                continue;
            }
            self.record_unrenamed_symbol(
                ast,
                semantic,
                renames,
                symbol,
                &mut len_mask,
                &mut unslotted_len_mask,
                &mut unslotted_single,
                &mut unslotted_map,
            );
        }
        self.finish_entry(
            idx,
            slot_start,
            slot_mask,
            has_high_slot,
            len_mask,
            unslotted_len_mask,
            unslotted_single,
            unslotted_map,
        )
    }

    #[expect(clippy::too_many_arguments)]
    #[cold]
    fn record_unrenamed_symbol<'ast: 'a>(
        &mut self,
        ast: &Ast<'ast>,
        semantic: &Semantic<'_>,
        renames: &'a Renames,
        symbol: SymbolId,
        len_mask: &mut u64,
        unslotted_len_mask: &mut u64,
        unslotted_single: &mut Option<(&'a [u8], ScopeBindings)>,
        unslotted_map: &mut Option<FxHashMap<&'a [u8], ScopeBindings>>,
    ) {
        let original = ast.get_wtf8(semantic.symbol(symbol).name).as_bytes();
        // `Renames::build` reserves every kept symbol name, so an unrenamed
        // symbol cannot collide with any generated name in `renames.names`.
        debug_assert!(
            !renames
                .names
                .iter()
                .any(|&name| ast.get_utf8(name).as_bytes() == original)
        );
        let len_bit = 1u64 << original.len().min(63);
        *len_mask |= len_bit;
        *unslotted_len_mask |= len_bit;
        if let Some(map) = unslotted_map {
            map.entry(original)
                .and_modify(|bindings| bindings.push(symbol))
                .or_insert(ScopeBindings::One(symbol));
        } else if let Some((existing_name, existing_bindings)) = unslotted_single {
            if *existing_name == original {
                existing_bindings.push(symbol);
            } else {
                let (existing_name, existing_bindings) = unslotted_single.take().unwrap();
                let mut names = FxHashMap::default();
                names.insert(existing_name, existing_bindings);
                names.insert(original, ScopeBindings::One(symbol));
                *unslotted_map = Some(names);
            }
        } else {
            *unslotted_single = Some((original, ScopeBindings::One(symbol)));
        }
    }

    #[expect(clippy::too_many_arguments)]
    fn finish_entry(
        &mut self,
        idx: usize,
        slot_start: usize,
        slot_mask: [u64; 2],
        has_high_slot: bool,
        len_mask: u64,
        unslotted_len_mask: u64,
        unslotted_single: Option<(&'a [u8], ScopeBindings)>,
        unslotted_map: Option<FxHashMap<&'a [u8], ScopeBindings>>,
    ) -> Option<u32> {
        let slot_len = self.slots.len() - slot_start;
        if slot_len > SMALL_SCOPE_LIMIT {
            self.slots[slot_start..].sort_unstable_by_key(|&(slot, _)| slot);
        }
        let unslotted = if let Some(map) = unslotted_map {
            UnslottedBindings::Map(map)
        } else if let Some((name, bindings)) = unslotted_single {
            UnslottedBindings::One(name, bindings)
        } else {
            UnslottedBindings::Empty
        };
        if slot_len == 0 && matches!(unslotted, UnslottedBindings::Empty) {
            self.index[idx] = EMPTY_SCOPE;
            return None;
        }
        let entry_idx = self.entries.len() as u32;
        self.entries.push(ScopeEntry {
            slot_mask,
            len_mask,
            unslotted_len_mask,
            slot_start: slot_start as u32,
            slot_len: slot_len as u32,
            has_high_slot,
            unslotted,
        });
        self.index[idx] = entry_idx;
        Some(entry_idx)
    }
}

/// Computes DFS pre-order subtree end indices `scope_end[s]` for every scope
/// `s`, returning `None` if `semantic.iter_scopes()` is not in strict DFS
/// pre-order (for example when a class decorator scope attaches to an outer
/// parent). When `Some(ends)` is returned, scope `v` lies inside scope `u` iff
/// `u <= v && v < ends[u]`.
fn compute_scope_ends(semantic: &Semantic<'_>) -> Option<Vec<u32>> {
    let scope_count = semantic.iter_scopes().size_hint().1.unwrap_or(0);
    if scope_count == 0 {
        return Some(Vec::new());
    }
    let mut ends = vec![0u32; scope_count];
    let mut stack: Vec<u32> = Vec::with_capacity(32);
    for (idx, entry) in semantic.iter_scopes().enumerate() {
        if entry.id.index() != idx || idx >= scope_count {
            return None;
        }
        match entry.scope.parent.map(|parent| parent.index() as u32) {
            None => {
                if !stack.is_empty() {
                    return None;
                }
            }
            Some(parent) => {
                while let Some(&top) = stack.last() {
                    if top == parent {
                        break;
                    }
                    ends[top as usize] = idx as u32;
                    stack.pop();
                }
                if stack.last().copied() != Some(parent) {
                    return None;
                }
            }
        }
        stack.push(idx as u32);
    }
    let total = scope_count as u32;
    while let Some(top) = stack.pop() {
        ends[top as usize] = total;
    }
    Some(ends)
}

/// All references, ordered by tree position.
enum SortedReferences {
    /// `semantic.iter_references()` is already sorted by tree position and
    /// densely indexed `0..len`, so `starts[i]` corresponds to
    /// `ReferenceId::from_usize(i)`.
    InOrder(Vec<u32>),
    /// Fallback when references are out of tree order or sparse.
    Sorted(Vec<(u32, ReferenceId)>),
}

impl SortedReferences {
    fn new(order: &super::order::TreeOrder, semantic: &Semantic<'_>) -> Self {
        let count = semantic.iter_references().size_hint().1.unwrap_or(0);
        let raw_data = order.node_slice();
        let node_count = raw_data.len();
        let mut starts = Vec::with_capacity(count);
        let mut in_order = true;
        let mut prev = 0u32;
        for entry in semantic.iter_references() {
            let node = entry.reference.node;
            let idx = node.index();
            let start = if idx < node_count {
                let raw = raw_data[idx];
                if raw & CONTAINER_BIT == 0 {
                    raw
                } else {
                    order.start(node)
                }
            } else {
                0
            };
            if start < prev || entry.id.index() != starts.len() {
                in_order = false;
                break;
            }
            prev = start;
            starts.push(start);
        }
        if in_order {
            return Self::InOrder(starts);
        }
        let mut references = Vec::with_capacity(count);
        for entry in semantic.iter_references() {
            references.push((order.start(entry.reference.node), entry.id));
        }
        references.sort_unstable_by_key(|entry| entry.0);
        Self::Sorted(references)
    }

    #[inline]
    fn reference_id(&self, index: usize) -> ReferenceId {
        match self {
            Self::InOrder(_) => ReferenceId::from_usize(index),
            Self::Sorted(refs) => refs[index].1,
        }
    }

    #[inline]
    fn partition_start(&self, start: u32) -> usize {
        match self {
            Self::InOrder(starts) => starts.partition_point(|&s| s < start),
            Self::Sorted(refs) => refs.partition_point(|&(s, _)| s < start),
        }
    }

    #[inline]
    fn find_in_range<T>(
        &self,
        first: usize,
        end: u32,
        mut f: impl FnMut(usize, ReferenceId) -> Option<T>,
    ) -> Option<T> {
        match self {
            Self::InOrder(starts) => {
                for (offset, &start) in starts[first..].iter().enumerate() {
                    if start >= end {
                        break;
                    }
                    let index = first + offset;
                    if let Some(found) = f(index, ReferenceId::from_usize(index)) {
                        return Some(found);
                    }
                }
                None
            }
            Self::Sorted(refs) => {
                for (offset, &(start, id)) in refs[first..].iter().enumerate() {
                    if start >= end {
                        break;
                    }
                    if let Some(found) = f(first + offset, id) {
                        return Some(found);
                    }
                }
                None
            }
        }
    }
}

/// One extent whose references move with a candidate, paired with its own
/// function scope range `[fn_scope_start, fn_scope_end)` when DFS pre-order
/// scope ranges are available.
#[derive(Clone, Copy)]
struct MovedExtent {
    extent: Extent,
    moving: bool,
    fn_scope_start: u32,
    fn_scope_end: u32,
}

/// Borrowed or lazily computed DFS pre-order subtree end indices per scope.
enum ScopeEnds<'a> {
    Borrowed(&'a [u32]),
    Owned(Vec<u32>),
    None,
}

impl<'a> ScopeEnds<'a> {
    #[inline]
    fn as_slice(&self) -> Option<&[u32]> {
        match self {
            Self::Borrowed(slice) => Some(slice),
            Self::Owned(vec) => Some(vec),
            Self::None => None,
        }
    }
}

/// Reusable state for `MovedFunctions::decide`'s shadow analysis across rounds
/// and repeated `decide` calls.
struct ShadowContext<'a> {
    /// All references, by tree position.
    references: SortedReferences,
    /// DFS pre-order subtree end per scope, if scopes are in strict DFS
    /// pre-order.
    scope_ends: ScopeEnds<'a>,
    /// `(use_extent.start, candidate_index)` sorted by `use_extent.start`.
    by_use: Vec<(u32, usize)>,
    /// The `visit_stamp` that last visited each candidate.
    visited: Vec<u32>,
    visit_stamp: u32,
    stack: Vec<MovedExtent>,
    extents: Vec<MovedExtent>,
    between_maps: Vec<u32>,
    scopes: ScopeCache<'a>,
}

impl<'a> ShadowContext<'a> {
    fn new(
        order: &super::order::TreeOrder,
        semantic: &Semantic<'_>,
        renames: &'a Renames,
        candidates: &[Candidate],
    ) -> Self {
        let references = SortedReferences::new(order, semantic);
        let scope_ends = if let Some(ends) = renames.scope_ends() {
            ScopeEnds::Borrowed(ends)
        } else if candidates.len() > 64 {
            compute_scope_ends(semantic).map_or(ScopeEnds::None, ScopeEnds::Owned)
        } else {
            ScopeEnds::None
        };
        let mut by_use: Vec<(u32, usize)> = candidates
            .iter()
            .enumerate()
            .map(|(index, candidate)| (candidate.use_extent.start, index))
            .collect();
        by_use.sort_unstable_by_key(|&(start, _)| start);
        let scope_count = if candidates.len() > 64 {
            semantic.iter_scopes().size_hint().1.unwrap_or(0)
        } else {
            0
        };
        Self {
            references,
            scope_ends,
            by_use,
            visited: vec![0; candidates.len()],
            visit_stamp: 0,
            stack: Vec::new(),
            extents: Vec::new(),
            between_maps: Vec::new(),
            scopes: ScopeCache::new(scope_count),
        }
    }

    #[inline]
    fn fn_scope_range(&self, semantic: &Semantic<'_>, function: Expr) -> (u32, u32) {
        if let Some(ends) = self.scope_ends.as_slice()
            && let Some(scope) = semantic.scope_of(function.node_id())
        {
            let start = scope.index();
            if start < ends.len() {
                return (start as u32, ends[start]);
            }
        }
        (u32::MAX, 0)
    }

    fn set_candidates(&mut self, candidates: &[Candidate]) {
        self.by_use.clear();
        self.by_use.extend(
            candidates
                .iter()
                .enumerate()
                .map(|(index, candidate)| (candidate.use_extent.start, index)),
        );
        self.by_use.sort_unstable_by_key(|&(start, _)| start);
        self.visited.resize(candidates.len(), 0);
    }

    fn collect_extents(
        &mut self,
        semantic: &Semantic<'_>,
        candidates: &[Candidate],
        root: &Candidate,
        moves: &dyn Fn(usize) -> bool,
    ) {
        self.visit_stamp = self.visit_stamp.wrapping_add(1);
        if self.visit_stamp == 0 {
            self.visited.fill(0);
            self.visit_stamp = 1;
        }
        let stamp = self.visit_stamp;
        self.stack.clear();
        self.extents.clear();
        let (fn_scope_start, fn_scope_end) = self.fn_scope_range(semantic, root.function);
        self.stack.push(MovedExtent {
            extent: root.extent,
            moving: true,
            fn_scope_start,
            fn_scope_end,
        });
        // The extents whose references move with the candidate, and whether
        // the code of each moves with it: a nested candidate moves into the
        // moving code only when it moves.
        while let Some(item) = self.stack.pop() {
            self.extents.push(item);
            let extent = item.extent;
            let first = self
                .by_use
                .partition_point(|&(start, _)| start < extent.start);
            for &(start, nested) in &self.by_use[first..] {
                if start >= extent.end {
                    break;
                }
                if self.visited[nested] != stamp {
                    let nested_candidate = &candidates[nested];
                    let nested_extent = nested_candidate.extent;
                    if !extent.contains(nested_extent) {
                        self.visited[nested] = stamp;
                        let (nested_start, nested_end) =
                            self.fn_scope_range(semantic, nested_candidate.function);
                        self.stack.push(MovedExtent {
                            extent: nested_extent,
                            moving: item.moving && moves(nested),
                            fn_scope_start: nested_start,
                            fn_scope_end: nested_end,
                        });
                    }
                }
            }
        }
    }

    /// Updates `shadowed` for one round of move decisions, returning
    /// `(unshadowed, still_shadowed)` where `unshadowed` is whether any
    /// candidate transitioned from `Some` to `None` and `still_shadowed` is
    /// whether any candidate remains `Some`.
    ///
    /// A binding of a scope between the use and the declaration of each
    /// candidate that shadows one of its free names, if the candidate would
    /// move to where one does, or that a free name reads, if the candidate
    /// would leave the scope of the binding.
    ///
    /// Names are compared as they are printed, which a repeated pass without
    /// mangling sees as the original names.
    ///
    /// A function that moves into another function brings its free names
    /// along, so they count as free names of the enclosing function too. Every
    /// nested candidate counts, whether it moves or not, and `moves` tells
    /// whether a candidate, by index, moves. A later round only removes
    /// shadows, so a candidate that the previous round did not shadow stays
    /// unshadowed, and the search for a candidate that it shadows resumes at
    /// the reference that shadowed it. A use that `replaced` accepts is
    /// replaced, so a binding cannot shadow it, and a binding that `removed`
    /// accepts shadows nothing.
    #[expect(clippy::too_many_arguments)]
    fn update<'ast: 'a>(
        &mut self,
        ast: &Ast<'ast>,
        context: &Context<'a, 'ast>,
        removed: &dyn Fn(SymbolId) -> bool,
        replaced: &dyn Fn(ReferenceId) -> bool,
        moves: &dyn Fn(usize) -> bool,
        candidates: &[Candidate],
        first_round: bool,
        leaving_unchanged: bool,
        shadowed: &mut [Option<Shadow>],
    ) -> (bool, bool) {
        let (semantic, renames, order) = (context.semantic, context.renames, context.order);
        let mut unshadowed = false;
        let mut still_shadowed = false;
        for (index, candidate) in candidates.iter().enumerate() {
            let resume = if first_round {
                None
            } else {
                match shadowed[index] {
                    Some(shadow) => Some(shadow),
                    None => continue,
                }
            };
            if candidate.between.is_empty() {
                continue;
            }
            // The binding that shadowed the candidate still shadows the name of
            // the reference that the last round found, unless it is removed now.
            let kept = resume.filter(|shadow| !removed(shadow.blocker));
            let mut extents_built = false;
            if let Some(shadow) = kept {
                let ref_id = self.references.reference_id(shadow.reference);
                if !replaced(ref_id) {
                    if leaving_unchanged || shadow.single_extent {
                        shadowed[index] = Some(shadow);
                        still_shadowed = true;
                        continue;
                    }
                    self.collect_extents(semantic, candidates, candidate, moves);
                    extents_built = true;
                    if reference_is_shadowed(semantic, order, &self.extents, replaced, ref_id) {
                        shadowed[index] = Some(shadow);
                        still_shadowed = true;
                        continue;
                    }
                }
            }
            self.between_maps.clear();
            let mut any_slot_mask = [0u64; 2];
            let mut any_high_slots = false;
            let mut any_len_mask = 0u64;
            let mut any_unslotted_len_mask = 0u64;
            for &scope in &candidate.between {
                if let Some(map_idx) = self.scopes.get_or_insert(ast, semantic, renames, scope) {
                    let entry = &self.scopes.entries[map_idx as usize];
                    any_slot_mask[0] |= entry.slot_mask[0];
                    any_slot_mask[1] |= entry.slot_mask[1];
                    any_high_slots |= entry.has_high_slot;
                    any_len_mask |= entry.len_mask;
                    any_unslotted_len_mask |= entry.unslotted_len_mask;
                    self.between_maps.push(map_idx);
                }
            }
            if self.between_maps.is_empty() {
                if resume.is_some() {
                    shadowed[index] = None;
                    unshadowed = true;
                }
                continue;
            }
            if !extents_built {
                self.collect_extents(semantic, candidates, candidate, moves);
            }
            let references = &self.references;
            let extents = &self.extents;
            let between_maps = &self.between_maps;
            let scope_entries = &self.scopes.entries;
            let slots = &self.scopes.slots;
            let name_to_slot = &mut self.scopes.name_to_slot;
            let any_slotted = (any_slot_mask[0] | any_slot_mask[1]) != 0 || any_high_slots;
            // The innermost live binding for a slotted printed name already
            // known to pass `any_slot_mask`/`any_high_slots`.
            let find_live_slot = |slot: u32| {
                between_maps.iter().find_map(|&map_idx| {
                    scope_entries[map_idx as usize].find_live_slot(slots, slot, removed)
                })
            };
            // Extents are visited in the same order in each round.
            let first_extent = resume.map_or(0, |shadow| shadow.extent);
            let single_extent = extents.len() == 1;
            let found =
                extents[first_extent..]
                    .iter()
                    .enumerate()
                    .find_map(|(offset, &moved_extent)| {
                        let extent = moved_extent.extent;
                        let fn_scope_start = moved_extent.fn_scope_start;
                        let fn_scope_end = moved_extent.fn_scope_end;
                        let extent_index = first_extent + offset;
                        let first = match resume {
                            Some(shadow) if shadow.extent == extent_index => shadow.reference,
                            _ => references.partition_start(extent.start),
                        };
                        references.find_in_range(first, extent.end, |reference_index, id| {
                            let reference = semantic.reference(id);
                            let uncertain = reference.flags.is_uncertain();
                            // Only a resolved reference of a renamed symbol is
                            // renamed, so its symbol has its slot.
                            let slot = match reference.symbol {
                                Some(symbol) if !uncertain => {
                                    renames.symbol_slot(symbol).map(|s| s as u32)
                                }
                                _ => None,
                            };
                            // Cheap pre-filter before inspecting declarations or
                            // scope entries. Because `Renames::build` reserves
                            // every unrenamed symbol and unresolved reference,
                            // a non-uncertain unrenamed reference can only
                            // collide with an unslotted binding.
                            let len_bit = if let Some(slot) = slot {
                                if slot < 128 {
                                    if any_slot_mask[(slot >> 6) as usize] & (1u64 << (slot & 63))
                                        == 0
                                    {
                                        return None;
                                    }
                                } else if !any_high_slots {
                                    return None;
                                }
                                0
                            } else {
                                if !uncertain && any_unslotted_len_mask == 0 {
                                    return None;
                                }
                                let len_bit = 1u64 << reference.name.len().min(63);
                                let mask = if uncertain {
                                    any_len_mask
                                } else {
                                    any_unslotted_len_mask
                                };
                                if mask & len_bit == 0 {
                                    return None;
                                }
                                len_bit
                            };
                            // Fast path: if all declarations of this symbol lie
                            // within `extent`, then `extent` contains both the
                            // declarations and `reference`, so it is never shadowed.
                            if let Some(symbol) = reference.symbol {
                                let mut decls = semantic.declarations(symbol);
                                if decls.len() == 1 {
                                    let decl = decls.next().unwrap();
                                    if fn_scope_start < fn_scope_end {
                                        let home = decl.scope.index() as u32;
                                        if home >= fn_scope_start && home < fn_scope_end {
                                            debug_assert!(extent.contains(order.extent(decl.node)));
                                            return None;
                                        }
                                    }
                                    if extent.contains(order.extent(decl.node)) {
                                        return None;
                                    }
                                } else if decls.all(|decl| extent.contains(order.extent(decl.node)))
                                {
                                    return None;
                                }
                            }
                            let blocker = if let Some(slot) = slot {
                                find_live_slot(slot)?
                            } else {
                                let name = ast.get_utf8(reference.name).as_bytes();
                                let slotted_hit =
                                    if uncertain && any_slotted && !renames.names.is_empty() {
                                        let lookup = name_to_slot.get_or_insert_with(|| {
                                            Box::new(RenameLookup::new(ast, renames))
                                        });
                                        ((lookup.len_mask & len_bit) != 0)
                                            .then(|| lookup.map.get(name).copied())
                                            .flatten()
                                    } else {
                                        debug_assert!(
                                            uncertain
                                                || !renames
                                                    .names
                                                    .iter()
                                                    .any(|&n| ast.get_utf8(n).as_bytes() == name)
                                        );
                                        None
                                    };
                                if let Some(slot) = slotted_hit {
                                    if slot < 128 {
                                        if any_slot_mask[(slot >> 6) as usize]
                                            & (1u64 << (slot & 63))
                                            == 0
                                        {
                                            return None;
                                        }
                                    } else if !any_high_slots {
                                        return None;
                                    }
                                    find_live_slot(slot)?
                                } else {
                                    if any_unslotted_len_mask & len_bit == 0 {
                                        return None;
                                    }
                                    between_maps.iter().find_map(|&map_idx| {
                                        let entry = &scope_entries[map_idx as usize];
                                        if entry.unslotted_len_mask & len_bit == 0 {
                                            return None;
                                        }
                                        entry.find_live_unslotted(name, removed)
                                    })?
                                }
                            };
                            let is_shadowed = if single_extent {
                                !replaced(id)
                            } else {
                                reference_is_shadowed(semantic, order, extents, replaced, id)
                            };
                            is_shadowed.then_some(Shadow {
                                blocker,
                                extent: extent_index,
                                reference: reference_index,
                                single_extent,
                            })
                        })
                    });
            shadowed[index] = found;
            if found.is_some() {
                still_shadowed = true;
            } else if resume.is_some() {
                unshadowed = true;
            }
        }
        (unshadowed, still_shadowed)
    }
}

/// Whether a reference with a shadowed name is shadowed. A moved reference is
/// replaced, and a binding declared in moved code moves with it. A reference in
/// a nested function that stays sees the bindings of that function.
fn reference_is_shadowed(
    semantic: &Semantic<'_>,
    order: &super::order::TreeOrder,
    extents: &[MovedExtent],
    replaced: &dyn Fn(ReferenceId) -> bool,
    id: ReferenceId,
) -> bool {
    if replaced(id) {
        return false;
    }
    let reference = semantic.reference(id);
    let Some(symbol) = reference.symbol else {
        return true;
    };
    let position = order.extent(reference.node);
    !semantic.declarations(symbol).all(|declaration| {
        let declared = order.extent(declaration.node);
        extents.iter().any(|entry| {
            entry.extent.contains(declared) && (entry.moving || entry.extent.contains(position))
        })
    })
}

/// A binding that shadows a free name of a candidate, and where the search
/// found it.
#[derive(Clone, Copy)]
struct Shadow {
    blocker: SymbolId,
    /// The index of the extent that holds the reference.
    extent: usize,
    /// The index of the reference in the sorted references.
    reference: usize,
    /// Whether the candidate had no nested candidate extents when shadowed.
    single_extent: bool,
}
