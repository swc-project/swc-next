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
    Ast, CallExpression, ChainExpression, CommentKind, Expr, ExprData, FunctionType, NodeId,
    NodeKind, NodeKindData, ScopeId, Span, SymbolId, VariableKind, Visit, VisitWith,
};
use swc_next_ecma_semantic::{
    NameResolution, ReferenceId, Semantic, Symbol, SymbolFlags, scope::ScopeKind,
};

use super::{
    collapse::has_annotation,
    order::Extent,
    reduce::{Context, Declarations, Declarator, keeps_left, reads_follow, sorted_references},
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
    /// Bindings that may name a function, until they have one use left
    /// outside removed code. Each has a flag that is set when the binding
    /// must be checked again on every update: a new binding, or one whose
    /// check is not decided yet (`Found::NotYet`), such as an alias of a
    /// binding with more than one use left, or a `var` declarator in a block
    /// that can still join the top level. Without the flag, the binding had
    /// more than one use left and is checked again only when it loses a use.
    pending: Vec<(SymbolId, bool)>,
    loops: Loops,
    /// Tree positions of the references and bindings named `await`,
    /// sorted, computed lazily only when an arrow function with parameters is
    /// inspected.
    awaits: Option<Vec<u32>>,
}

impl MovedFunctions {
    /// Collects the local bindings that may name a function that moves.
    pub(super) fn collect(
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) -> Self {
        let mut may_move = IdSet::default();
        let pending: Vec<_> = context
            .semantic
            .iter_symbols()
            .filter(|entry| may_name_function(ast, context, declarations, entry.id, entry.symbol))
            .map(|entry| {
                may_move.insert(entry.id);
                (entry.id, true)
            })
            .collect();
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
                &mut self.awaits,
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
                    self.kept.insert(function.node_id());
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
    pub(super) fn decide(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        removed: &dyn Fn(SymbolId) -> bool,
        replaced: &dyn Fn(ReferenceId) -> bool,
        references: &mut Vec<(u32, ReferenceId)>,
    ) -> bool {
        let semantic = context.semantic;
        let prev_len = self.candidates.len();
        let candidates = without_carried_private_names(std::mem::take(&mut self.candidates));
        let candidates = without_moved_await_operators(ast, context, candidates);
        let candidates = without_deep_moves(semantic, candidates);
        if candidates.len() != prev_len && !self.candidate_functions.is_empty() {
            self.candidate_functions.clear();
            for candidate in &candidates {
                if let Some(func) = eligible_candidate_function(semantic, candidate) {
                    self.candidate_functions.insert(candidate.use_id, func);
                }
            }
        }
        let (shadowed, moving) = if candidates.is_empty() {
            (Vec::new(), Vec::new())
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
            let mut shadow_state = candidates
                .iter()
                .any(|candidate| !candidate.between.is_empty())
                .then(|| {
                    if references.is_empty() {
                        *references = sorted_references(context.order, semantic);
                    }
                    ShadowContext::new(context.order, semantic, &candidates)
                });
            let mut shadowed = vec![None; candidates.len()];
            let mut can_move = vec![None; candidates.len()];
            let mut moving = Vec::new();
            let mut moved = IdSet::default();
            let mut aliases = Vec::new();
            let mut leaving = IdSet::default();
            let mut replaced_uses = IdSet::default();
            let mut leaving_count = 0usize;
            let mut first_round = true;
            loop {
                let (unshadowed, still_shadowed) = match &mut shadow_state {
                    Some(state) => state.update(
                        ast,
                        context,
                        &|symbol| {
                            removed(symbol) || leaving.contains(symbol) && !keeps_name(symbol)
                        },
                        &|id| replaced(id) || replaced_uses.contains(id),
                        &|index| leaving.contains(candidates[index].symbol),
                        &candidates,
                        first_round,
                        references,
                        &mut shadowed,
                    ),
                    None => (false, false),
                };
                if !first_round && !unshadowed {
                    break;
                }
                self.moving(
                    ast,
                    context,
                    removed,
                    &candidates,
                    &shadowed,
                    &mut can_move,
                    &mut moving,
                    &mut moved,
                    &mut aliases,
                );
                if moving.len() == leaving_count || !still_shadowed {
                    break;
                }
                leaving.clear();
                replaced_uses.clear();
                leaving_count = 0;
                for &index in &moving {
                    if leaving.insert(candidates[index].symbol) {
                        leaving_count += 1;
                    }
                    replaced_uses.insert(candidates[index].use_id);
                }
                first_round = false;
            }
            (shadowed, moving)
        };
        // A function that is removed now does not need to move.
        if !self.uses.is_empty() {
            let mut uses = IdSet::default();
            for &index in &moving {
                uses.insert(semantic.reference(candidates[index].use_id).node);
            }
            for candidate in &candidates {
                if removed(candidate.symbol) {
                    uses.insert(semantic.reference(candidate.use_id).node);
                }
            }
            if !self.uses.keys().all(|node| uses.contains(*node)) {
                self.candidates = candidates;
                return false;
            }
        }
        self.uses.clear();
        self.use_nodes = IdSet::default();
        self.declarations = IdSet::default();
        self.declarators = IdSet::default();
        self.blockers = IdSet::default();
        for shadow in shadowed.into_iter().flatten() {
            for declaration in semantic.declarations(shadow.blocker) {
                self.blockers.insert(declaration.node);
            }
        }
        for index in moving {
            self.insert(semantic, &candidates[index]);
        }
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
            if shadowed.is_some() {
                continue;
            }
            let eligible = *can_move[index].get_or_insert_with(|| {
                if removed(candidate.symbol) || self.kept.contains(candidate.function.node_id()) {
                    return false;
                }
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

/// The candidates without those whose use, after the moves of the
/// candidates that hold it, is enclosed by `MAX_MOVE_DEPTH` functions or
/// more. A function that stays in place holds the functions that move into
/// it at its declaration, so the nesting starts again there. Whether a
/// candidate moves is not known yet, so every other candidate counts as a
/// move, which can only overcount the depth, except in functions that hold
/// each other's uses, which no code reaches.
fn without_deep_moves(semantic: &Semantic<'_>, candidates: Vec<Candidate>) -> Vec<Candidate> {
    if candidates.is_empty() {
        return candidates;
    }
    let mut functions: FxHashMap<NodeId, Holders> =
        FxHashMap::with_capacity_and_hasher(candidates.len(), Default::default());
    for (index, candidate) in candidates.iter().enumerate() {
        functions
            .entry(candidate.function.node_id())
            .and_modify(|holders| holders.push(index))
            .or_insert(Holders::One(index));
    }
    // The functions that enclose each use, once found, and whether the
    // depth of each candidate is being found.
    let mut depths: Vec<Option<u32>> = vec![None; candidates.len()];
    let mut finding = vec![false; candidates.len()];
    let mut stack = Vec::new();
    for start in 0..candidates.len() {
        if depths[start].is_some() {
            continue;
        }
        stack.push(start);
        while let Some(&index) = stack.last() {
            if depths[index].is_some() {
                stack.pop();
                continue;
            }
            finding[index] = true;
            if let Some(depth) = use_depth(
                semantic,
                &candidates[index],
                &functions,
                &depths,
                &finding,
                &mut stack,
            ) {
                depths[index] = Some(depth);
                stack.pop();
            }
        }
    }
    if depths
        .iter()
        .all(|depth| depth.is_some_and(|depth| depth < MAX_MOVE_DEPTH))
    {
        return candidates;
    }
    candidates
        .into_iter()
        .zip(depths)
        .filter_map(|(candidate, depth)| {
            depth
                .is_some_and(|depth| depth < MAX_MOVE_DEPTH)
                .then_some(candidate)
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
    functions: &FxHashMap<NodeId, Holders>,
    depths: &[Option<u32>],
    finding: &[bool],
    stack: &mut Vec<usize>,
) -> Option<u32> {
    let mut depth = 0;
    let mut scope = Some(semantic.reference(candidate.use_id).scope);
    while let Some(id) = scope {
        let data = semantic.scope(id);
        if data.kind == ScopeKind::Function {
            if let Some(holders) = functions.get(&data.node) {
                let holders = holders.as_slice();
                let before = stack.len();
                for &holder in holders {
                    if depths[holder].is_none() && !finding[holder] {
                        stack.push(holder);
                    }
                }
                if stack.len() > before {
                    return None;
                }
                if let Some(outer) = holders
                    .iter()
                    .filter_map(|&holder| depths[holder])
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
        || matches!(
            ast.get_wtf8(symbol_data.name).as_bytes(),
            b"arguments" | b"__proto__"
        )
    {
        return false;
    }
    let declaration = semantic.declaration(symbol_data.declaration);
    let matches_init = if flags.contains(SymbolFlags::FUNCTION) {
        declarations.function(symbol, declaration.node).is_some()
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
    };
    matches_init && semantic.declarations(symbol).len() == 1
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
    // An annotation applies to the first code after it, past white space
    // and the comments that follow it. Collect the candidate call starts
    // before inspecting the AST so we only track calls at annotated offsets.
    let comments = ast.comments();
    let mut kept = vec![true; comments.len()];
    let mut pairs = Vec::new();
    let mut targets = FxHashSet::default();
    let mut min_target = u32::MAX;
    let mut max_target = 0u32;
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
        pairs.push((applies_to, parenthesized));
        targets.insert(applies_to);
        min_target = min_target.min(applies_to);
        max_target = max_target.max(applies_to);
        if parenthesized != applies_to {
            targets.insert(parenthesized);
            min_target = min_target.min(parenthesized);
            max_target = max_target.max(parenthesized);
        }
    }

    // Fast path: scan the flat node-kind table instead of walking the full AST.
    // When every annotated offset has at most one matching call in the arena and
    // is not nested in an optional chain, the arena scan finds the exact calls
    // (marking an unreachable detached call is unobservable). Fall back to a
    // tree walk only on ambiguous offsets (e.g. `/* #__PURE__ */ f()()` or
    // optional-chain calls).
    let mut calls: FxHashMap<u32, CallExpression> = FxHashMap::default();
    let mut ambiguous = false;
    for (index, &kind) in ast.node_kinds().raw.iter().enumerate() {
        match kind {
            NodeKind::CallExpression => {
                let node_id = NodeId::from_usize(index);
                let start = ast.span(node_id).start;
                if start >= min_target
                    && start <= max_target
                    && targets.contains(&start)
                    && let NodeKindData::CallExpression(call) = ast.kind_data(node_id)
                    && calls.insert(start, call).is_some()
                {
                    ambiguous = true;
                }
            }
            NodeKind::ChainExpression if !ambiguous => {
                let node_id = NodeId::from_usize(index);
                if let NodeKindData::ChainExpression(chain) = ast.kind_data(node_id) {
                    let mut expr = chain.expression(ast);
                    loop {
                        expr = match ast.expr_data(expr) {
                            ExprData::MemberExpression(member) => member.object(ast),
                            ExprData::CallExpression(call) => call.callee(ast),
                            _ => break,
                        };
                        if let ExprData::CallExpression(call) = ast.expr_data(expr) {
                            let start = ast.span(call.node_id()).start;
                            if start >= min_target
                                && start <= max_target
                                && targets.contains(&start)
                            {
                                ambiguous = true;
                                break;
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    if !ambiguous {
        for &(applies_to, parenthesized) in &pairs {
            if applies_to != parenthesized
                && calls.contains_key(&applies_to)
                && calls.contains_key(&parenthesized)
            {
                ambiguous = true;
                break;
            }
        }
    }
    let calls = if ambiguous {
        let mut visitor = Calls {
            ast,
            targets: &targets,
            min_target,
            max_target,
            calls: FxHashMap::default(),
            chained: FxHashSet::default(),
        };
        visitor.visit_program(ast.root_program());
        visitor.calls
    } else {
        calls
    };

    let mut marked = Vec::new();
    for (applies_to, parenthesized) in pairs {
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

/// Collects the outermost call that starts at each annotated position in a tree.
struct Calls<'a, 'b> {
    ast: &'b Ast<'a>,
    targets: &'b FxHashSet<u32>,
    min_target: u32,
    max_target: u32,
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

    fn visit_chain_expression(&mut self, chain: ChainExpression) {
        let ast = self.ast;
        let mut expr = chain.expression(ast);
        loop {
            expr = match ast.expr_data(expr) {
                ExprData::MemberExpression(member) => member.object(ast),
                ExprData::CallExpression(call) => call.callee(ast),
                _ => break,
            };
            if let ExprData::CallExpression(call) = ast.expr_data(expr) {
                let start = ast.span(call.node_id()).start;
                if start >= self.min_target
                    && start <= self.max_target
                    && self.targets.contains(&start)
                {
                    self.chained.insert(call.node_id());
                }
            }
        }
        chain.visit_children_with(self);
    }

    fn visit_call_expression(&mut self, call: CallExpression) {
        let ast = self.ast;
        let start = ast.span(call.node_id()).start;
        if start >= self.min_target
            && start <= self.max_target
            && self.targets.contains(&start)
            && !self.chained.contains(&call.node_id())
        {
            // A call is visited before the calls in its callee.
            self.calls.entry(start).or_insert(call);
        }
        call.visit_children_with(self);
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
    awaits: &mut Option<Vec<u32>>,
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
                let awaits = awaits.get_or_insert_with(|| await_names(ast, context));
                if awaits.is_empty() {
                    false
                } else {
                    let params = context.order.extent(formal.node_id());
                    let first = awaits.partition_point(|&start| start < params.start);
                    awaits.get(first).is_some_and(|&start| start < params.end)
                }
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

/// The tree positions of the references and bindings that are printed as
/// `await`, sorted.
fn await_names(ast: &Ast<'_>, context: &Context<'_, '_>) -> Vec<u32> {
    let (semantic, renames, order) = (context.semantic, context.renames, context.order);
    let await_slot = renames.names.iter().position(|name| name == "await");
    let mut starts: Vec<u32> = Vec::new();
    for entry in semantic.iter_references() {
        let reference = entry.reference;
        let is_await = match await_slot {
            None => {
                ast.get_utf8(reference.name).as_bytes() == b"await"
                    && renames.slot(reference.node).is_none()
            }
            Some(slot) => match renames.slot(reference.node) {
                Some(node_slot) => node_slot == slot,
                None => ast.get_utf8(reference.name).as_bytes() == b"await",
            },
        };
        if is_await {
            starts.push(order.extent(reference.node).start);
        }
    }
    for entry in semantic.iter_symbols() {
        let name = ast.get_wtf8(entry.symbol.name).as_bytes();
        if await_slot.is_none() && name != b"await" {
            continue;
        }
        for declaration in semantic.declarations(entry.id) {
            let is_await = match await_slot {
                None => renames.slot(declaration.node).is_none(),
                Some(slot) => match renames.slot(declaration.node) {
                    Some(node_slot) => node_slot == slot,
                    None => name == b"await",
                },
            };
            if is_await {
                starts.push(order.extent(declaration.node).start);
            }
        }
    }
    starts.sort_unstable();
    starts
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
            context
                .globals
                .get(&expr.node_id())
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

const UNSET_DECL_END: u32 = u32::MAX;
const UNBUILT_SCOPE: u32 = u32::MAX - 1;
const EMPTY_SCOPE: u32 = u32::MAX;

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

/// Printed-name lookup table for a single scope.
enum ScopeMap<'a> {
    One(&'a [u8], ScopeBindings),
    Map(FxHashMap<&'a [u8], ScopeBindings>),
}

struct ScopeEntry<'a> {
    len_mask: u64,
    bindings: ScopeMap<'a>,
}

impl<'a> ScopeEntry<'a> {
    fn find_live(&self, name: &[u8], removed: &dyn Fn(SymbolId) -> bool) -> Option<SymbolId> {
        match &self.bindings {
            ScopeMap::One(key, bindings) => (*key == name)
                .then(|| bindings.find_live(removed))
                .flatten(),
            ScopeMap::Map(map) => map.get(name)?.find_live(removed),
        }
    }
}

/// Lazily built cache of printed-name bindings for scopes traversed during
/// shadow analysis, reused across candidates and fixed-point rounds.
#[derive(Default)]
struct ScopeCache<'a> {
    /// Indexed by `ScopeId::index()`: `UNBUILT_SCOPE`, `EMPTY_SCOPE`, or an
    /// index into `entries`.
    index: Vec<u32>,
    entries: Vec<ScopeEntry<'a>>,
}

impl<'a> ScopeCache<'a> {
    fn get_or_insert(
        &mut self,
        ast: &'a Ast<'_>,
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
        // The name of a function expression is bound in the function's scope,
        // but a parameter or a declaration with the same name hides it from
        // `bindings`.
        let node = semantic.scope(scope).node;
        let own_name = match ast.kind_data(node) {
            NodeKindData::Function(function) => function
                .id(ast)
                .and_then(|binding| semantic.symbol_of(binding.node_id()))
                .filter(|&symbol| semantic.scope_of_symbol(symbol) == scope),
            _ => None,
        };
        let mut len_mask = 0u64;
        let mut single: Option<(&'a [u8], ScopeBindings)> = None;
        let mut map: Option<FxHashMap<&'a [u8], ScopeBindings>> = None;
        for symbol in semantic.bindings(scope).chain(own_name) {
            let symbol_data = semantic.symbol(symbol);
            let original = ast.get_wtf8(symbol_data.name).as_bytes();
            let declaration = semantic.declaration(symbol_data.declaration);
            let name = printed(renames, declaration.node, original);
            len_mask |= 1u64 << name.len().min(63);
            if let Some(map) = &mut map {
                map.entry(name)
                    .and_modify(|bindings| bindings.push(symbol))
                    .or_insert(ScopeBindings::One(symbol));
            } else if let Some((existing_name, existing_bindings)) = &mut single {
                if *existing_name == name {
                    existing_bindings.push(symbol);
                } else {
                    let (existing_name, existing_bindings) = single.take().unwrap();
                    let mut names = FxHashMap::default();
                    names.insert(existing_name, existing_bindings);
                    names.insert(name, ScopeBindings::One(symbol));
                    map = Some(names);
                }
            } else {
                single = Some((name, ScopeBindings::One(symbol)));
            }
        }
        let bindings = if let Some(map) = map {
            ScopeMap::Map(map)
        } else if let Some((name, bindings)) = single {
            ScopeMap::One(name, bindings)
        } else {
            self.index[idx] = EMPTY_SCOPE;
            return None;
        };
        let entry_idx = self.entries.len() as u32;
        self.entries.push(ScopeEntry { len_mask, bindings });
        self.index[idx] = entry_idx;
        Some(entry_idx)
    }
}

/// Reusable state for `MovedFunctions::decide`'s shadow analysis across rounds.
struct ShadowContext<'a> {
    /// `(use_extent.start, candidate_index)` sorted by `use_extent.start`.
    by_use: Vec<(u32, usize)>,
    /// The `visit_stamp` that last visited each candidate.
    visited: Vec<u32>,
    visit_stamp: u32,
    stack: Vec<(Extent, bool)>,
    extents: Vec<(Extent, bool)>,
    between_maps: Vec<u32>,
    scopes: ScopeCache<'a>,
    /// Bounding extent `[min(start), max(end))` of all declarations of each
    /// symbol, indexed by `SymbolId::index()`. Unset slots use
    /// `Extent { start: 0, end: UNSET_DECL_END }`, which no valid extent
    /// contains.
    decl_bounds: Vec<Extent>,
    /// Symbols with more than one declaration.
    multi_decl: IdSet<SymbolId>,
}

impl<'a> ShadowContext<'a> {
    fn new(
        order: &super::order::TreeOrder,
        semantic: &Semantic<'_>,
        candidates: &[Candidate],
    ) -> Self {
        let mut by_use: Vec<(u32, usize)> = candidates
            .iter()
            .enumerate()
            .map(|(index, candidate)| (candidate.use_extent.start, index))
            .collect();
        by_use.sort_unstable_by_key(|&(start, _)| start);
        let unset = Extent {
            start: 0,
            end: UNSET_DECL_END,
        };
        let mut decl_bounds: Vec<Extent> = Vec::new();
        let mut multi_decl = IdSet::default();
        for entry in semantic.iter_declarations() {
            let symbol = entry.declaration.symbol;
            let idx = symbol.index();
            let extent = order.extent(entry.declaration.node);
            if idx == decl_bounds.len() {
                decl_bounds.push(extent);
            } else if idx > decl_bounds.len() {
                decl_bounds.resize(idx, unset);
                decl_bounds.push(extent);
            } else {
                let bound = &mut decl_bounds[idx];
                if bound.end == UNSET_DECL_END {
                    *bound = extent;
                } else {
                    multi_decl.insert(symbol);
                    bound.start = bound.start.min(extent.start);
                    bound.end = bound.end.max(extent.end);
                }
            }
        }
        Self {
            by_use,
            visited: vec![0; candidates.len()],
            visit_stamp: 0,
            stack: Vec::new(),
            extents: Vec::new(),
            between_maps: Vec::new(),
            scopes: ScopeCache::default(),
            decl_bounds,
            multi_decl,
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
    fn update(
        &mut self,
        ast: &'a Ast<'_>,
        context: &Context<'a, '_>,
        removed: &dyn Fn(SymbolId) -> bool,
        replaced: &dyn Fn(ReferenceId) -> bool,
        moves: &dyn Fn(usize) -> bool,
        candidates: &[Candidate],
        first_round: bool,
        references: &[(u32, ReferenceId)],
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
            self.between_maps.clear();
            let mut any_len_mask = 0u64;
            for &scope in &candidate.between {
                if let Some(map_idx) = self.scopes.get_or_insert(ast, semantic, renames, scope) {
                    any_len_mask |= self.scopes.entries[map_idx as usize].len_mask;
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
            self.visit_stamp = self.visit_stamp.wrapping_add(1);
            if self.visit_stamp == 0 {
                self.visited.fill(0);
                self.visit_stamp = 1;
            }
            let stamp = self.visit_stamp;
            self.stack.clear();
            self.extents.clear();
            self.stack.push((candidate.extent, true));
            // The extents whose references move with the candidate, and whether
            // the code of each moves with it: a nested candidate moves into the
            // moving code only when it moves.
            while let Some((extent, moving)) = self.stack.pop() {
                self.extents.push((extent, moving));
                let first = self
                    .by_use
                    .partition_point(|&(start, _)| start < extent.start);
                for &(start, nested) in &self.by_use[first..] {
                    if start >= extent.end {
                        break;
                    }
                    if self.visited[nested] != stamp {
                        let nested_extent = candidates[nested].extent;
                        if !extent.contains(nested_extent) {
                            self.visited[nested] = stamp;
                            self.stack.push((nested_extent, moving && moves(nested)));
                        }
                    }
                }
            }
            let extents = &self.extents;
            let decl_bounds = &self.decl_bounds;
            let multi_decl = &self.multi_decl;
            let between_maps = &self.between_maps;
            let scope_entries = &self.scopes.entries;
            // Whether a reference with a shadowed name is shadowed. A moved
            // reference is replaced, and a binding declared in moved code moves
            // with it. A reference in a nested function that stays sees the
            // bindings of that function.
            let shadows = |id: ReferenceId| {
                if replaced(id) {
                    return false;
                }
                let reference = semantic.reference(id);
                let Some(symbol) = reference.symbol else {
                    return true;
                };
                let position = order.extent(reference.node);
                if !multi_decl.contains(symbol)
                    && let Some(&declared) = decl_bounds.get(symbol.index())
                    && declared.end != UNSET_DECL_END
                {
                    return !extents.iter().any(|&(extent, moving)| {
                        extent.contains(declared) && (moving || extent.contains(position))
                    });
                }
                !semantic.declarations(symbol).all(|declaration| {
                    let declared = order.extent(declaration.node);
                    extents.iter().any(|&(extent, moving)| {
                        extent.contains(declared) && (moving || extent.contains(position))
                    })
                })
            };
            if let Some(shadow) = kept
                && shadows(references[shadow.reference].1)
            {
                shadowed[index] = Some(shadow);
                still_shadowed = true;
                continue;
            }
            // The innermost binding with a name that is not removed.
            let binding = |name: &[u8]| {
                let len_bit = 1u64 << name.len().min(63);
                if any_len_mask & len_bit == 0 {
                    return None;
                }
                between_maps.iter().find_map(|&map_idx| {
                    let entry = &scope_entries[map_idx as usize];
                    if entry.len_mask & len_bit == 0 {
                        return None;
                    }
                    entry.find_live(name, removed)
                })
            };
            // Extents are visited in the same order in each round.
            let first_extent = resume.map_or(0, |shadow| shadow.extent);
            let single_extent = extents.len() == 1;
            let found =
                extents[first_extent..]
                    .iter()
                    .enumerate()
                    .find_map(|(offset, &(extent, _))| {
                        let extent_index = first_extent + offset;
                        let first = match resume {
                            Some(shadow) if shadow.extent == extent_index => shadow.reference,
                            _ => references.partition_point(|(start, _)| *start < extent.start),
                        };
                        references[first..]
                            .iter()
                            .enumerate()
                            .take_while(|(_, (start, _))| *start < extent.end)
                            .find_map(|(reference_offset, &(_, id))| {
                                let reference = semantic.reference(id);
                                // Fast path: if all declarations of this symbol lie
                                // within `extent`, then `extent` contains both the
                                // declarations and `reference`, so `shadows(id)` is
                                // guaranteed false regardless of `moving`.
                                let bound = reference
                                    .symbol
                                    .and_then(|symbol| decl_bounds.get(symbol.index()).copied());
                                if let Some(bound) = bound
                                    && extent.contains(bound)
                                {
                                    return None;
                                }
                                // Only a resolved reference of a renamed symbol is
                                // renamed, so its symbol has its slot.
                                let name = match reference.resolution() {
                                    NameResolution::Resolved(symbol) => renames.symbol_slot(symbol),
                                    _ => None,
                                }
                                .map_or_else(
                                    || ast.get_utf8(reference.name).as_bytes(),
                                    |slot| renames.names[slot].as_bytes(),
                                );
                                let blocker = binding(name)?;
                                let is_shadowed = if single_extent
                                    && (reference.symbol.is_none()
                                        || bound.is_some_and(|bound| bound.end != UNSET_DECL_END))
                                {
                                    !replaced(id)
                                } else {
                                    shadows(id)
                                };
                                is_shadowed.then_some(Shadow {
                                    blocker,
                                    extent: extent_index,
                                    reference: first + reference_offset,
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

/// A binding that shadows a free name of a candidate, and where the search
/// found it.
#[derive(Clone, Copy)]
struct Shadow {
    blocker: SymbolId,
    /// The index of the extent that holds the reference.
    extent: usize,
    /// The index of the reference in the sorted references.
    reference: usize,
}

/// The name of a binding or reference node as it is printed.
fn printed<'a>(renames: &'a Renames, node: NodeId, original: &'a [u8]) -> &'a [u8] {
    match renames.slot(node) {
        Some(slot) => renames.names[slot].as_bytes(),
        None => original,
    }
}
