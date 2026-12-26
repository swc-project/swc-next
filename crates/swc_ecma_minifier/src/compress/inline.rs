//! Moves single-use local functions to their only reference (`reduce_funcs`).
//!
//! Avoids moving into loops, deeply nested scopes, or calls annotated with
//! `/* #__NOINLINE__ */`.
//!
//! ```js
//! // Before (inside a function or with `top_level: true`, `inline: false`)
//! function f(a) { return a + 1; }
//! f(x);
//!
//! // After
//! (function(a) { return a + 1; })(x);
//! ```

use std::cell::Cell;

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Ast, BindingIdentifier, BindingPattern, Expr, ExprData, FormalParameterItemData,
    FormalParameterPatternData, FormalParameters, Function, FunctionType, IdentifierReference,
    JsxIdentifier, NodeId, NodeKind, NodeKindData, ScopeId, Stmt, SymbolId, VariableKind, Visit,
    VisitWith,
};
use swc_next_ecma_semantic::{
    Declaration, ReferenceId, Semantic, SymbolFlags,
    scope::{ScopeFlags, ScopeKind},
};

pub(super) use super::annotations::{noinline, pure_annotation};
use super::{
    annotations::{PURE_ANNOTATIONS, annotated_before, has_annotation},
    order::Extent,
    reduce::{Context, Declarations, Declarator, FunctionLikeDecl, keeps_left, reads_follow},
    value::{Value, skip_parentheses},
};
use crate::{id_set::IdSet, mangle::Renames, node_flags::NodeFlags};

/// The uses of a binding outside removed code.
#[derive(Clone, Copy)]
enum LiveUses {
    None,
    One(ReferenceId),
    /// A `FunctionDeclaration` with one live use outside its own extent and
    /// at least one live read-only self-reference inside its own extent.
    OneRecursive(ReferenceId),
    Many,
}

/// Single-use functions, and the moves decided for them.
///
/// The state is lazily boxed so programs with no local function candidates pay
/// only a null pointer in `Reduction` and `Candidates`.
#[derive(Default)]
pub(super) struct MovedFunctions {
    inner: Option<Box<MovedFunctionsInner>>,
}

#[derive(Default)]
struct MovedFunctionsInner {
    /// The keys of `uses`, which the traversal tests for each reference.
    use_nodes: IdSet<NodeId>,
    /// Bindings whose declarators are removed.
    declarators: IdSet<NodeId>,
    /// Function declarations that are removed, by function node.
    declarations: IdSet<NodeId>,
    /// Moved function declarations that still have live self-references inside
    /// their bodies and keep their names as named function expressions, by
    /// function node.
    recursive: IdSet<NodeId>,
    /// Incremented whenever `uses` or `recursive` is rebuilt by `decide`.
    revision: u32,
    /// The function that replaces each moved reference.
    uses: FxHashMap<NodeId, Expr>,
    /// The keys of `targets`.
    functions: IdSet<NodeId>,
    /// The only use of each function that may move, by function node. Only
    /// that use can call such a function, so its code runs after the use is
    /// evaluated, whether or not the function moves.
    targets: FxHashMap<NodeId, ReferenceId>,
    /// Bindings that keep a function from moving because they shadow one of
    /// its free names, by binding. `collapse_vars` keeps them, so a repeated
    /// pass makes the same decision.
    blockers: IdSet<NodeId>,
    /// The only uses of functions that do not move because the use is in a
    /// nested function or class, paired with the enclosing execution container
    /// of their declaration when `Boundary::None` rejected the move (`None`
    /// when unconditionally blocked, e.g. `Boundary::Arrow`). `inline` keeps a
    /// call that would lift such a use out of its nesting relative to that
    /// container, which only a second pass would move then; see `iife`.
    nested_uses: Vec<(NodeId, Option<NodeId>)>,
    /// The entries of `nested_uses` that came from `Found::NestedRecursive`,
    /// whose bindings stay pending and can still become candidates.
    nested_recursive_uses: IdSet<NodeId>,
    candidates: Vec<Candidate>,
    /// Whether any candidate in `candidates` came from a recursive function
    /// declaration.
    has_recursive_candidates: bool,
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
    /// Flat arena holding the `between` scopes of every candidate.
    between_scopes: Vec<ScopeId>,
    loops: Loops,
    /// Slot of `"await"` in `renames.names`, computed lazily only when an
    /// arrow function with parameters is inspected.
    await_slot: Option<Option<usize>>,
}

impl MovedFunctions {
    /// Collects the local bindings that may name a function that moves, and
    /// immediately evaluates those that already have a single use.
    #[inline(never)]
    pub(super) fn collect(
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) -> Self {
        let semantic = context.semantic;
        let mut inner: Option<Box<MovedFunctionsInner>> = None;
        let mut decl_scope_cache: Option<(ScopeId, Extent)> = None;
        declarations.for_each_function_like_symbol(|symbol, raw| {
            if !context.in_function.contains(symbol) {
                return;
            }
            let uses = semantic.uses(symbol);
            if uses.is_empty() {
                return;
            }
            MovedFunctionsInner::collect_symbol(
                ast,
                context,
                declarations,
                &mut inner,
                &mut decl_scope_cache,
                symbol,
                raw,
                uses,
            );
        });
        Self { inner }
    }

    /// Whether `id` is a reference replaced by a moved function.
    #[inline]
    pub(super) fn has_moved_use(&self, id: NodeId) -> bool {
        self.inner
            .as_deref()
            .is_some_and(|inner| inner.use_nodes.contains(id))
    }

    /// The moved function expression replacing reference `id`, if any.
    #[inline]
    pub(super) fn moved_use(&self, id: NodeId) -> Option<Expr> {
        self.inner
            .as_deref()
            .and_then(|inner| inner.uses.get(&id).copied())
    }

    /// The set and map of moved uses when non-empty.
    #[inline]
    pub(super) fn moved_uses(&self) -> Option<(&IdSet<NodeId>, &FxHashMap<NodeId, Expr>)> {
        self.inner
            .as_deref()
            .filter(|inner| !inner.uses.is_empty())
            .map(|inner| (&inner.use_nodes, &inner.uses))
    }

    /// Records removed moved-function declarator bindings into `flags`.
    #[inline]
    pub(super) fn write_declarator_flags(&self, flags: &mut NodeFlags) {
        if let Some(inner) = self.inner.as_deref()
            && !inner.declarators.is_known_empty()
        {
            for node in inner.declarators.iter() {
                flags.set_constant_binding(node);
            }
        }
    }

    /// Calls `f` with each moved reference node.
    #[inline]
    pub(super) fn for_each_use_node(&self, mut f: impl FnMut(NodeId)) {
        if let Some(inner) = self.inner.as_deref() {
            for &node in inner.uses.keys() {
                f(node);
            }
        }
    }

    /// Number of moved references.
    #[inline]
    pub(super) fn uses_len(&self) -> usize {
        self.inner.as_deref().map_or(0, |inner| inner.uses.len())
    }

    /// Whether function declaration `node` is removed because it moves.
    #[inline]
    pub(super) fn is_moved_declaration(&self, node: NodeId) -> bool {
        self.inner
            .as_deref()
            .is_some_and(|inner| inner.declarations.contains(node))
    }

    /// Whether moved function declaration `node` still has live self-references
    /// inside its body and keeps its name as a named function expression.
    #[inline]
    pub(super) fn is_recursive(&self, node: NodeId) -> bool {
        self.inner
            .as_deref()
            .is_some_and(|inner| inner.recursive.contains(node))
    }

    /// Revision incremented whenever `uses` or `recursive` is rebuilt by
    /// `decide`.
    #[inline]
    pub(super) fn revision(&self) -> u32 {
        self.inner.as_deref().map_or(0, |inner| inner.revision)
    }

    /// Whether binding `node` has its declarator removed because it moves.
    #[inline]
    pub(super) fn is_moved_declarator(&self, node: NodeId) -> bool {
        self.inner
            .as_deref()
            .is_some_and(|inner| inner.declarators.contains(node))
    }

    /// Whether binding `node` must stay in place for `collapse_vars` because
    /// its declarator moves or it blocks a function from moving.
    #[inline]
    pub(super) fn blocks_collapse(&self, node: NodeId) -> bool {
        self.inner
            .as_deref()
            .is_some_and(|inner| inner.declarators.contains(node) || inner.blockers.contains(node))
    }

    /// Whether `node` is a function that may move.
    #[inline]
    pub(super) fn has_function(&self, node: NodeId) -> bool {
        self.inner
            .as_deref()
            .is_some_and(|inner| inner.functions.contains(node))
    }

    /// The single target use of a function that may move, if any.
    #[inline]
    pub(super) fn target(&self, node: NodeId) -> Option<ReferenceId> {
        let inner = self.inner.as_deref()?;
        inner
            .functions
            .contains(node)
            .then(|| inner.targets.get(&node).copied())
            .flatten()
    }

    /// Lookup tables for functions that may move and their target uses.
    #[inline]
    pub(super) fn targets_lookup(
        &self,
    ) -> Option<(&IdSet<NodeId>, &FxHashMap<NodeId, ReferenceId>)> {
        self.inner
            .as_deref()
            .filter(|inner| !inner.targets.is_empty())
            .map(|inner| (&inner.functions, &inner.targets))
    }

    /// The only uses of functions that do not move because the use is in a
    /// nested function or class, paired with their declaration's enclosing
    /// execution container when applicable.
    #[inline]
    pub(super) fn nested_uses(&self) -> &[(NodeId, Option<NodeId>)] {
        self.inner
            .as_deref()
            .map_or(&[], |inner| &inner.nested_uses)
    }

    /// Whether any symbol is still pending a future `update`.
    #[inline]
    pub(super) fn has_pending(&self) -> bool {
        self.inner
            .as_deref()
            .is_some_and(|inner| !inner.pending.is_empty())
    }

    /// The function that a candidate variable read by `use_id` names, when
    /// the variable holds it whenever the use runs: its declarator is at the
    /// top level of its function, see `function_of`, and the use follows the
    /// declarator outside nested functions and classes, which can run
    /// earlier.
    #[inline]
    pub(super) fn candidate_function(&self, use_id: ReferenceId) -> Option<Expr> {
        let inner = self.inner.as_deref()?;
        if inner.candidate_functions.is_empty() {
            return None;
        }
        inner.candidate_functions.get(&use_id).copied()
    }

    /// Whether any single-use function candidate has been collected.
    #[inline]
    pub(super) fn has_candidates(&self) -> bool {
        self.inner
            .as_deref()
            .is_some_and(|inner| !inner.candidates.is_empty())
    }

    /// Number of collected single-use function candidates.
    #[inline]
    pub(super) fn candidates_len(&self) -> usize {
        self.inner
            .as_deref()
            .map_or(0, |inner| inner.candidates.len())
    }

    /// Number of symbols still pending a future `update`.
    #[inline]
    pub(super) fn pending_len(&self) -> usize {
        self.inner.as_deref().map_or(0, |inner| inner.pending.len())
    }

    /// Whether any single-use variable-declared function is currently eligible
    /// for `candidate_function`.
    #[inline]
    pub(super) fn has_candidate_functions(&self) -> bool {
        self.inner
            .as_deref()
            .is_some_and(|inner| !inner.candidate_functions.is_empty())
    }

    /// Whether any symbol is still pending or already eligible for
    /// `candidate_function`.
    #[inline]
    pub(super) fn has_may_move(&self) -> bool {
        self.inner
            .as_deref()
            .is_some_and(|inner| !inner.pending.is_empty() || !inner.candidate_functions.is_empty())
    }

    /// Whether `symbol` is still pending or already eligible for
    /// `candidate_function`.
    #[inline]
    pub(super) fn may_move(&self, symbol: SymbolId) -> bool {
        self.inner
            .as_deref()
            .is_some_and(|inner| inner.may_move.contains(symbol))
    }

    /// Symbols that may still move if their live use count drops to one.
    #[inline]
    pub(super) fn pending_symbols(&self) -> impl Iterator<Item = SymbolId> + '_ {
        let slice = self
            .inner
            .as_deref()
            .map_or(&[][..], |inner| &inner.pending);
        slice.iter().map(|&(symbol, _)| symbol)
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
        live_count: impl Fn(SymbolId) -> usize,
        is_removed: impl Fn(ReferenceId) -> bool,
        lost: impl Fn(SymbolId) -> bool,
    ) {
        let Some(inner) = self.inner.as_deref_mut() else {
            return;
        };
        inner.update(ast, context, declarations, live_count, is_removed, lost);
    }

    /// Decides which functions move, after unused declarations and inlined
    /// reads are found. A removed binding does not shadow, a removed or
    /// replaced read is not shadowed, and a removed function does not move. An alias
    /// moves only when the function it names moves to it.
    ///
    /// When moves were decided before, the new decision applies only if
    /// every function that moved still moves. Returns whether it applies.
    #[expect(clippy::too_many_arguments)]
    pub(super) fn decide<'s, 'a>(
        &mut self,
        ast: &Ast<'a>,
        context: &Context<'s, 'a>,
        removed: impl Fn(SymbolId) -> bool,
        replaced: impl Fn(ReferenceId) -> bool,
        removed_references: &IdSet<ReferenceId>,
        removed_count: usize,
        state: &mut Option<Box<MoveDecisionState<'s>>>,
    ) -> bool {
        let Some(inner) = self.inner.as_deref_mut() else {
            return true;
        };
        inner.decide(
            ast,
            context,
            removed,
            replaced,
            removed_references,
            removed_count,
            state,
        )
    }
}

impl MovedFunctionsInner {
    #[inline(never)]
    fn new_for_collect(declarations: &Declarations) -> Box<Self> {
        let mut moved = Box::new(Self {
            loops: Loops::new(&declarations.loops),
            ..Self::default()
        });
        let fn_count = declarations.function_count();
        if fn_count > 64 {
            moved.may_move.grow_to(declarations.symbol_decl_len());
            moved.pending.reserve(fn_count);
            moved.candidates.reserve(fn_count / 2);
            moved.targets.reserve(fn_count / 2);
            moved.between_scopes.reserve(fn_count);
        }
        moved
    }

    #[expect(clippy::too_many_arguments)]
    #[inline(never)]
    fn collect_symbol(
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        inner: &mut Option<Box<Self>>,
        decl_scope_cache: &mut Option<(ScopeId, Extent)>,
        symbol: SymbolId,
        raw: u32,
        uses: &[ReferenceId],
    ) {
        let Some(decl) = declarations.decode_function_like_decl(raw) else {
            return;
        };
        let Some((flags, declaration, resolved)) =
            match_function_like_decl(ast, context, declarations, symbol, decl)
        else {
            return;
        };
        let moved = inner.get_or_insert_with(|| Self::new_for_collect(declarations));
        let (use_id, recursive) = if uses.len() == 1 {
            (uses[0], false)
        } else {
            let function = if flags.contains(SymbolFlags::FUNCTION)
                && !flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
            {
                match resolved {
                    KnownDecl::Function(function) => Some(function),
                    KnownDecl::Lookup => declarations.function(symbol, declaration.node),
                    KnownDecl::Declarator(_) => None,
                }
            } else {
                None
            };
            let Some(function) = function else {
                moved.may_move.insert(symbol);
                moved.pending.push((symbol, false));
                return;
            };
            match classify_function_uses_initial(ast, context, symbol, declaration, function, uses)
            {
                LiveUses::One(use_id) => (use_id, false),
                LiveUses::OneRecursive(use_id) => (use_id, true),
                LiveUses::None => return,
                LiveUses::Many => {
                    moved.may_move.insert(symbol);
                    moved.pending.push((symbol, false));
                    return;
                }
            }
        };
        let semantic = context.semantic;
        let initial_live = |symbol: SymbolId| {
            live_uses_with_count(
                ast,
                context,
                declarations,
                &|s| semantic.uses(s).len(),
                &|_| false,
                symbol,
            )
        };
        let found = candidate_with_decl(
            ast,
            context,
            declarations,
            &moved.loops,
            decl_scope_cache,
            &mut moved.await_slot,
            &mut moved.between_scopes,
            &initial_live,
            symbol,
            flags,
            declaration,
            resolved,
            use_id,
            recursive,
        );
        match found {
            Found::Candidate(candidate) => {
                if moved.record_candidate(semantic, candidate) {
                    moved.may_move.insert(symbol);
                }
            }
            Found::Kept(function) => {
                if moved.kept.insert(function.node_id()) {
                    moved.kept_count += 1;
                }
            }
            Found::Never => {}
            Found::Nested(use_node, container) => {
                moved.nested_uses.push((use_node, container));
            }
            Found::NestedRecursive {
                use_node,
                container,
                waits_on_alias,
            } => {
                if moved.nested_recursive_uses.insert(use_node) {
                    moved.nested_uses.push((use_node, container));
                }
                moved.may_move.insert(symbol);
                moved.pending.push((symbol, waits_on_alias));
            }
            Found::NotYet => {
                moved.may_move.insert(symbol);
                moved.pending.push((symbol, true));
            }
        }
    }

    /// Records a newly found candidate and returns whether it is eligible for
    /// `candidate_function`.
    fn record_candidate(&mut self, semantic: &Semantic<'_>, candidate: Candidate) -> bool {
        let use_node = candidate.use_node;
        if self.nested_recursive_uses.remove(use_node) {
            self.nested_uses.retain(|&(node, _)| node != use_node);
        }
        let function = candidate.function.node_id();
        // An alias holds the function until its own use.
        if candidate.source.is_some() {
            self.targets.insert(function, candidate.use_id);
        } else {
            self.targets.entry(function).or_insert(candidate.use_id);
        }
        self.functions.insert(function);
        if candidate.recursive_symbol.is_some() {
            self.has_recursive_candidates = true;
        }
        let eligible = if let Some(func) =
            eligible_candidate_function(semantic, &self.between_scopes, &candidate)
        {
            self.candidate_functions.insert(candidate.use_id, func);
            true
        } else {
            false
        };
        self.candidates.push(candidate);
        eligible
    }

    fn update(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        live_count: impl Fn(SymbolId) -> usize,
        is_removed: impl Fn(ReferenceId) -> bool,
        lost: impl Fn(SymbolId) -> bool,
    ) {
        let mut pending = std::mem::take(&mut self.pending);
        let mut decl_scope_cache: Option<(ScopeId, Extent)> = None;
        let live = |symbol: SymbolId| {
            live_uses_with_count(ast, context, declarations, &live_count, &is_removed, symbol)
        };
        pending.retain_mut(|(symbol, waits)| {
            let symbol = *symbol;
            if !*waits && !lost(symbol) {
                return true;
            }
            let (use_id, recursive) = match live(symbol) {
                LiveUses::One(use_id) => (use_id, false),
                LiveUses::OneRecursive(use_id) => (use_id, true),
                LiveUses::None => {
                    self.may_move.remove(symbol);
                    return false;
                }
                LiveUses::Many => {
                    *waits = false;
                    return true;
                }
            };
            let semantic = context.semantic;
            let flags = semantic.symbol_flags(symbol);
            let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
            let found = candidate_with_decl(
                ast,
                context,
                declarations,
                &self.loops,
                &mut decl_scope_cache,
                &mut self.await_slot,
                &mut self.between_scopes,
                &live,
                symbol,
                flags,
                declaration,
                KnownDecl::Lookup,
                use_id,
                recursive,
            );
            match found {
                Found::Candidate(candidate) => {
                    if !self.record_candidate(context.semantic, candidate) {
                        self.may_move.remove(symbol);
                    }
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
                Found::Nested(use_node, container) => {
                    self.nested_uses.push((use_node, container));
                    self.may_move.remove(symbol);
                    false
                }
                Found::NestedRecursive {
                    use_node,
                    container,
                    waits_on_alias,
                } => {
                    if self.nested_recursive_uses.insert(use_node) {
                        self.nested_uses.push((use_node, container));
                    }
                    *waits = waits_on_alias;
                    true
                }
                Found::NotYet => {
                    *waits = true;
                    true
                }
            }
        });
        self.pending = pending;
    }

    #[expect(clippy::too_many_arguments)]
    fn decide<'s, 'a>(
        &mut self,
        ast: &Ast<'a>,
        context: &Context<'s, 'a>,
        removed: impl Fn(SymbolId) -> bool,
        replaced: impl Fn(ReferenceId) -> bool,
        removed_references: &IdSet<ReferenceId>,
        removed_count: usize,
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
            let candidates =
                without_moved_await_operators(ast, context, &self.between_scopes, candidates);
            let candidates = without_deep_moves(semantic, &self.functions, candidates);
            if candidates.len() != prev_len && !self.candidate_functions.is_empty() {
                self.candidate_functions.clear();
                for candidate in &candidates {
                    if let Some(func) =
                        eligible_candidate_function(semantic, &self.between_scopes, candidate)
                    {
                        self.candidate_functions.insert(candidate.use_id, func);
                    }
                }
            }
            candidates
        };
        if state.is_none() && candidates.is_empty() {
            return true;
        }
        let state = &mut **state.get_or_insert_with(|| Box::new(MoveDecisionState::default()));
        let recheck_order = state.blocked_by_order && state.removed_count != removed_count;
        let recursive_changed = if self.has_recursive_candidates {
            let mut count = 0usize;
            let mut current = IdSet::default();
            for candidate in &candidates {
                let Some(fn_symbol) = candidate.recursive_symbol else {
                    continue;
                };
                if current.contains(fn_symbol) {
                    continue;
                }
                let extent = candidate.extent;
                let still_recursive = semantic.uses(fn_symbol).iter().any(|&id| {
                    !replaced(id)
                        && extent.contains(context.order.extent(semantic.reference(id).node))
                });
                if still_recursive {
                    current.insert(fn_symbol);
                    count += 1;
                }
            }
            let changed = !candidates_unchanged || count != state.recursive_count;
            state.recursive_symbols = current;
            state.recursive_count = count;
            changed
        } else {
            false
        };
        let can_resume = candidates_unchanged
            && !recursive_changed
            && self.kept_count == state.kept_count
            && !recheck_order
            && state
                .moving
                .iter()
                .all(|&index| !removed(candidates[index].symbol));
        if can_resume && !state.still_shadowed {
            self.candidates = candidates;
            return true;
        }
        let prev_moving_len = state.moving.len();
        let mut shadows_changed = !can_resume;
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
            // With `keep_fn_names` or live self-references, a moved function
            // declaration keeps its name, which then binds inside the function
            // and can shadow the free names of functions that move into it. Its
            // name still counts in its scope, which holds the function's scope
            // or is the declaration scope of the functions that move into it.
            let recursive_symbols = &state.recursive_symbols;
            let keeps_name = |symbol: SymbolId| {
                (context.options.keep_fn_names || recursive_symbols.contains(symbol))
                    && semantic
                        .symbol_flags(symbol)
                        .contains(SymbolFlags::FUNCTION)
            };
            let has_between = if can_resume {
                state.shadow_ctx.is_some()
            } else {
                let any_between = candidates
                    .iter()
                    .any(|candidate| candidate.between_len != 0);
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
                } else if recheck_order {
                    for entry in &mut state.can_move {
                        if *entry == Some(false) {
                            *entry = None;
                        }
                    }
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
                let (unshadowed, round_still_shadowed, round_changed) = if has_between {
                    state.shadow_ctx.as_mut().unwrap().update(
                        ast,
                        context,
                        |symbol| {
                            removed(symbol) || state.leaving.contains(symbol) && !keeps_name(symbol)
                        },
                        |id| replaced(id) || state.replaced_uses.contains(id),
                        |index| state.leaving.contains(candidates[index].symbol),
                        &candidates,
                        &self.between_scopes,
                        first_round,
                        leaving_unchanged,
                        &mut state.shadowed,
                    )
                } else {
                    (false, false, false)
                };
                shadows_changed |= round_changed;
                still_shadowed = round_still_shadowed;
                if !first_round && !unshadowed {
                    break;
                }
                self.moving(
                    ast,
                    context,
                    &removed,
                    removed_references,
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
                // `state.moving` grows monotonically across rounds within one
                // `decide` call, so only newly moving candidates need insertion.
                for &index in &state.moving {
                    if state.leaving.insert(candidates[index].symbol) {
                        state.leaving_count += 1;
                        state.replaced_uses.insert(candidates[index].use_id);
                    }
                }
                first_round = false;
                leaving_unchanged = false;
            }
            still_shadowed
        };
        if can_resume && state.moving.len() == prev_moving_len {
            if shadows_changed {
                self.blockers.clear();
                for shadow in state.shadowed.iter().flatten() {
                    for declaration in semantic.declarations(shadow.blocker) {
                        self.blockers.insert(declaration.node);
                    }
                }
            }
            state.removed_count = removed_count;
            state.still_shadowed = still_shadowed;
            state.blocked_by_order = state.can_move.contains(&Some(false));
            self.candidates = candidates;
            return true;
        }
        // A function that is removed now does not need to move.
        if !can_resume && !self.uses.is_empty() {
            let mut uses = IdSet::default();
            for &index in &state.moving {
                uses.insert(candidates[index].use_node);
            }
            for candidate in &candidates {
                if removed(candidate.symbol) {
                    uses.insert(candidate.use_node);
                }
            }
            if !self.uses.keys().all(|node| uses.contains(*node)) {
                if self.has_recursive_candidates {
                    for candidate in &candidates {
                        if let Some(fn_symbol) = candidate.recursive_symbol
                            && !state.recursive_symbols.contains(fn_symbol)
                        {
                            self.recursive.remove(candidate.function.node_id());
                        }
                    }
                }
                state.valid = false;
                self.candidates = candidates;
                return false;
            }
        }
        self.uses.clear();
        self.revision = self.revision.wrapping_add(1);
        self.use_nodes.clear();
        self.declarations.clear();
        self.recursive.clear();
        self.declarators.clear();
        self.blockers.clear();
        if !state.moving.is_empty() {
            self.uses.reserve(state.moving.len());
            let mut max_use_node = 0usize;
            let mut max_decl_node = 0usize;
            for &index in &state.moving {
                let candidate = &candidates[index];
                max_use_node = max_use_node.max(candidate.use_node.index());
                if candidate.declarator.is_none() {
                    max_decl_node = max_decl_node.max(candidate.function.node_id().index());
                }
            }
            self.use_nodes.grow_to(max_use_node + 1);
            if max_decl_node != 0 {
                self.declarations.grow_to(max_decl_node + 1);
            }
        }
        for shadow in state.shadowed.iter().flatten() {
            for declaration in semantic.declarations(shadow.blocker) {
                self.blockers.insert(declaration.node);
            }
        }
        for &index in &state.moving {
            let candidate = &candidates[index];
            let recursive = candidate
                .recursive_symbol
                .is_some_and(|symbol| state.recursive_symbols.contains(symbol));
            self.insert(candidate, recursive);
        }
        state.candidates_len = candidates.len();
        state.kept_count = self.kept_count;
        state.removed_count = removed_count;
        state.still_shadowed = still_shadowed;
        state.blocked_by_order = state.can_move.contains(&Some(false));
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
        removed: &impl Fn(SymbolId) -> bool,
        removed_references: &IdSet<ReferenceId>,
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
                        (!self.targets.is_empty()).then_some((&self.functions, &self.targets)),
                        removed_references,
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

    fn insert(&mut self, candidate: &Candidate, recursive: bool) {
        let function = candidate.function;
        match candidate.declarator {
            Some(_) => self.declarators.insert(candidate.binding),
            None => self.declarations.insert(function.node_id()),
        };
        if recursive {
            self.recursive.insert(function.node_id());
        }
        let node = candidate.use_node;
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
    by_use.sort_unstable_by_key(|&index| candidates[index].use_start);
    // Each round finds the candidates one more level out.
    loop {
        let mut changed = false;
        for (index, candidate) in candidates.iter().enumerate() {
            if private[index] {
                continue;
            }
            let first = by_use
                .partition_point(|&nested| candidates[nested].use_start < candidate.extent.start);
            if by_use[first..]
                .iter()
                .take_while(|&&nested| candidates[nested].use_start < candidate.extent.end)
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
    between_scopes: &[ScopeId],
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
                || !moved_awaits(
                    ast,
                    context,
                    between_scopes,
                    &candidates,
                    &arrows,
                    &results,
                    index,
                    0,
                )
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
#[expect(clippy::too_many_arguments)]
fn moved_awaits(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    between_scopes: &[ScopeId],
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
        candidate.between(between_scopes),
        candidate.use_extent(),
        &|node| {
            arrows.get(&node).is_some_and(|holders| {
                holders.iter().any(|&holder| {
                    moved_awaits(
                        ast,
                        context,
                        between_scopes,
                        candidates,
                        arrows,
                        results,
                        holder,
                        depth + 1,
                    )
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

const NO_HOLDER: u32 = u32::MAX;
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
    let scopes = semantic.scopes();
    // Fast path: when no candidate's use sits inside another candidate function
    // (and no use is nested at or past `MAX_MOVE_DEPTH`), skip building the
    // holder map and DFS buffers altogether.
    let mut fallback_start = None;
    for (index, candidate) in candidates.iter().enumerate() {
        let mut depth = 0u32;
        let mut scope = Some(candidate.use_scope);
        while let Some(id) = scope {
            let data = scopes[id];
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
    let mut function_heads: FxHashMap<NodeId, u32> =
        FxHashMap::with_capacity_and_hasher(candidates.len(), Default::default());
    let mut next_holder = vec![NO_HOLDER; candidates.len()];
    for (index, candidate) in candidates.iter().enumerate() {
        let idx = index as u32;
        if let Some(prev) = function_heads.insert(candidate.function.node_id(), idx) {
            next_holder[index] = prev;
        }
    }
    // The functions that enclose each use, once found (`DEPTH_UNCOMPUTED` before
    // visiting, `DEPTH_FINDING` while on the active DFS path). Candidates
    // before `fallback_start` were already proved `< MAX_MOVE_DEPTH` unless a
    // later candidate depends on them, in which case they are resolved lazily.
    let mut depths = vec![DEPTH_UNCOMPUTED; candidates.len()];
    let mut scope_depths = if candidates.len() > 64 {
        vec![DEPTH_UNCOMPUTED; semantic.scope_count()]
    } else {
        Vec::new()
    };
    let mut path = Vec::new();
    let mut stack = Vec::new();
    let mut any_too_deep = false;
    for start in fallback_start..candidates.len() {
        if depths[start] != DEPTH_UNCOMPUTED {
            continue;
        }
        depths[start] = DEPTH_FINDING;
        if let Some(depth) = use_depth(
            scopes,
            &candidates[start],
            candidate_functions,
            &function_heads,
            &next_holder,
            &depths,
            &mut scope_depths,
            &mut path,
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
                scopes,
                &candidates[index],
                candidate_functions,
                &function_heads,
                &next_holder,
                &depths,
                &mut scope_depths,
                &mut path,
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
#[expect(clippy::too_many_arguments)]
fn use_depth(
    scopes: &swc_next_allocator::IndexSlice<ScopeId, [swc_next_ecma_semantic::scope::Scope]>,
    candidate: &Candidate,
    candidate_functions: &IdSet<NodeId>,
    function_heads: &FxHashMap<NodeId, u32>,
    next_holder: &[u32],
    depths: &[u32],
    scope_depths: &mut [u32],
    path: &mut Vec<(ScopeId, u32)>,
    stack: &mut Vec<usize>,
) -> Option<u32> {
    let cache_scopes = !scope_depths.is_empty();
    if cache_scopes {
        let cached = scope_depths[candidate.use_scope.index()];
        if cached < DEPTH_FINDING {
            return Some(cached);
        }
        path.clear();
    }
    let mut depth = 0u32;
    let mut saw_cycle = false;
    let mut scope = Some(candidate.use_scope);
    let result = loop {
        let Some(id) = scope else {
            break depth;
        };
        if cache_scopes {
            let cached = scope_depths[id.index()];
            if cached < DEPTH_FINDING {
                break depth + cached;
            }
            path.push((id, depth));
        }
        let data = scopes[id];
        if data.kind == ScopeKind::Function {
            if candidate_functions.contains(data.node)
                && let Some(&head) = function_heads.get(&data.node)
            {
                let before = stack.len();
                let mut cur = head;
                while cur != NO_HOLDER {
                    let holder = cur as usize;
                    if depths[holder] == DEPTH_UNCOMPUTED {
                        stack.push(holder);
                    }
                    cur = next_holder[holder];
                }
                if stack.len() > before {
                    return None;
                }
                let mut max_outer = None;
                let mut cur = head;
                while cur != NO_HOLDER {
                    let holder = cur as usize;
                    let outer = depths[holder];
                    if outer == DEPTH_FINDING {
                        saw_cycle = true;
                    } else if outer < MAX_MOVE_DEPTH {
                        max_outer = Some(max_outer.map_or(outer, |m: u32| m.max(outer)));
                    }
                    cur = next_holder[holder];
                }
                if let Some(outer) = max_outer {
                    break depth + 1 + outer;
                }
            }
            depth += 1;
        }
        scope = data.parent;
    };
    if cache_scopes && !saw_cycle {
        for &(id, d_so_far) in path.iter() {
            scope_depths[id.index()] = result - d_so_far;
        }
    }
    Some(result)
}

/// Loop statements, which can run a use more than once. Their extents are
/// either nested or disjoint.
#[derive(Default)]
struct Loops {
    /// Start positions of loop extents, sorted ascending.
    starts: Vec<u32>,
    /// End positions parallel to `starts`.
    ends: Vec<u32>,
    /// The index of the innermost loop that holds each loop, or `u32::MAX`.
    parents: Vec<u32>,
}

impl Loops {
    const NO_PARENT: u32 = u32::MAX;

    fn new(loops: &[Extent]) -> Self {
        debug_assert!(loops.windows(2).all(|pair| pair[0].start < pair[1].start));
        let len = loops.len();
        if len == 0 {
            return Self::default();
        }
        let mut starts = Vec::with_capacity(len);
        let mut ends = Vec::with_capacity(len);
        let mut parents = Vec::with_capacity(len);
        let mut open: Vec<u32> = Vec::new();
        for (index, extent) in loops.iter().enumerate() {
            while open
                .last()
                .is_some_and(|&last| ends[last as usize] < extent.end)
            {
                open.pop();
            }
            starts.push(extent.start);
            ends.push(extent.end);
            parents.push(open.last().copied().unwrap_or(Self::NO_PARENT));
            open.push(index as u32);
        }
        Self {
            starts,
            ends,
            parents,
        }
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }

    /// Whether a loop inside `outer`, other than `outer`, holds `inner`.
    fn holds(&self, outer: Extent, inner: Extent) -> bool {
        if self.starts.is_empty() || inner.start < self.starts[0] {
            return false;
        }
        // Every loop that holds `inner` holds the last loop that starts
        // before it.
        let mut current = self.starts.partition_point(|&start| start <= inner.start) as u32;
        if current == 0 {
            return false;
        }
        current -= 1;
        while current != Self::NO_PARENT {
            let index = current as usize;
            let extent = Extent {
                start: self.starts[index],
                end: self.ends[index],
            };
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
    /// The function's own scope, if any.
    own_scope: Option<ScopeId>,
    /// The extent of the function.
    extent: Extent,
    /// The only reference.
    use_id: ReferenceId,
    /// The AST node of `use_id`.
    use_node: NodeId,
    /// The lexical scope of `use_id`.
    use_scope: ScopeId,
    /// The pre-order start of `use_id` (an `IdentifierReference` leaf).
    use_start: u32,
    /// Range `between_start..between_start + between_len` inside
    /// `MovedFunctions::between_scopes`: scopes between the reference and the
    /// declaration, innermost first, then the scopes that the function leaves,
    /// such as a block that holds a `var` declarator (excluding empty blocks).
    between_start: u32,
    between_len: u32,
    /// Whether one of `between` is a class.
    crosses_class: bool,
    /// Whether the function contains a private name.
    private: bool,
    /// Whether the function is an arrow function with a name printed as
    /// `await` in its parameters.
    await_params: bool,
    /// The `FunctionDeclaration` symbol when the function had live
    /// self-references inside its body when collected.
    recursive_symbol: Option<SymbolId>,
}

impl Candidate {
    #[inline]
    fn between<'a>(&self, scopes: &'a [ScopeId]) -> &'a [ScopeId] {
        let start = self.between_start as usize;
        &scopes[start..start + self.between_len as usize]
    }

    #[inline]
    fn use_extent(&self) -> Extent {
        Extent {
            start: self.use_start,
            end: self.use_start + u32::from(self.use_start != 0),
        }
    }
}

fn eligible_candidate_function(
    semantic: &Semantic<'_>,
    between_scopes: &[ScopeId],
    candidate: &Candidate,
) -> Option<Expr> {
    if candidate.recursive_symbol.is_some() {
        return None;
    }
    let declarator = candidate.declarator?;
    let nested = candidate.between(between_scopes).iter().any(|&scope| {
        matches!(
            semantic.scope(scope).kind,
            ScopeKind::Function
                | ScopeKind::FunctionBody
                | ScopeKind::Class
                | ScopeKind::StaticBlock
        )
    });
    (declarator.end <= candidate.use_start && !nested).then_some(candidate.function)
}

/// Classifies the live uses of `symbol` outside removed code using precomputed
/// live use counts. A `FunctionDeclaration` with one live outside use and
/// read-only resolved self-references inside its body is reported as
/// `LiveUses::OneRecursive`.
fn live_uses_with_count(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    declarations: &Declarations,
    live_count: &impl Fn(SymbolId) -> usize,
    is_removed: &impl Fn(ReferenceId) -> bool,
    symbol: SymbolId,
) -> LiveUses {
    let semantic = context.semantic;
    let count = live_count(symbol);
    if count == 0 {
        return LiveUses::None;
    }
    let raw_uses = semantic.uses(symbol);
    if count == 1 {
        let id = if raw_uses.len() == 1 {
            raw_uses[0]
        } else {
            raw_uses
                .iter()
                .copied()
                .find(|&id| !is_removed(id))
                .expect("live_uses count is 1")
        };
        return LiveUses::One(id);
    }
    let flags = semantic.symbol_flags(symbol);
    if !flags.contains(SymbolFlags::FUNCTION) || flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION) {
        return LiveUses::Many;
    }
    let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
    let Some(function) = declarations.function(symbol, declaration.node) else {
        return LiveUses::Many;
    };
    classify_function_uses(
        ast,
        context,
        symbol,
        declaration,
        function,
        raw_uses,
        is_removed,
    )
}

/// Whether a function declaration in a scope of `kind` can move to its use.
/// A program scope holds only the functions that `top_level` makes local.
#[inline]
fn is_function_home(kind: ScopeKind) -> bool {
    matches!(
        kind,
        ScopeKind::Function | ScopeKind::Global | ScopeKind::Module
    )
}

/// Whether `node` lies inside `extent`, avoiding `CONTAINER_BIT` tail lookups
/// for leaf references when `extent` is a visited container (`extent.start > 0`).
#[inline]
fn node_in_extent(order: &super::order::TreeOrder, extent: Extent, node: NodeId) -> bool {
    if extent.start != 0 {
        extent.contains_start(order.start(node))
    } else {
        extent.contains(order.extent(node))
    }
}

/// Fast initial classification of a non-Annex-B `FunctionDeclaration` with at
/// least two uses when no references have been removed yet. Checks the
/// endpoints first so multi-use functions with two outside uses return
/// `LiveUses::Many` in two lookups without scanning self-calls.
fn classify_function_uses_initial(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    symbol: SymbolId,
    declaration: Declaration,
    function: Function,
    raw_uses: &[ReferenceId],
) -> LiveUses {
    let semantic = context.semantic;
    let scope = semantic.scope(declaration.scope);
    if !is_function_home(scope.kind) || scope.node == function.node_id() {
        return LiveUses::Many;
    }
    let extent = context.order.extent(function.node_id());
    let len = raw_uses.len();
    debug_assert!(len >= 2);
    let last_outside = !node_in_extent(
        context.order,
        extent,
        semantic.reference(raw_uses[len - 1]).node,
    );
    let first_outside =
        !node_in_extent(context.order, extent, semantic.reference(raw_uses[0]).node);
    if last_outside && first_outside {
        return LiveUses::Many;
    }
    if len >= 3 {
        if last_outside
            && !node_in_extent(
                context.order,
                extent,
                semantic.reference(raw_uses[len - 2]).node,
            )
        {
            return LiveUses::Many;
        }
        if first_outside
            && !node_in_extent(context.order, extent, semantic.reference(raw_uses[1]).node)
        {
            return LiveUses::Many;
        }
    }
    let mut outside = None;
    let mut has_inside = false;
    for &id in raw_uses {
        let reference = semantic.reference(id);
        if node_in_extent(context.order, extent, reference.node) {
            if reference.symbol != Some(symbol)
                || !reference.flags.is_read_only()
                || ast.node_kind(reference.node) != NodeKind::IdentifierReference
            {
                return LiveUses::Many;
            }
            has_inside = true;
        } else {
            if outside.is_some() {
                return LiveUses::Many;
            }
            outside = Some(id);
        }
    }
    match (outside, has_inside) {
        (Some(id), true) => LiveUses::OneRecursive(id),
        (Some(id), false) => LiveUses::One(id),
        (None, _) => LiveUses::None,
    }
}

/// Classifies the live uses of a non-Annex-B `FunctionDeclaration` that has at
/// least two live uses.
fn classify_function_uses(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    symbol: SymbolId,
    declaration: Declaration,
    function: Function,
    raw_uses: &[ReferenceId],
    is_removed: &impl Fn(ReferenceId) -> bool,
) -> LiveUses {
    let semantic = context.semantic;
    let scope = semantic.scope(declaration.scope);
    if !is_function_home(scope.kind) || scope.node == function.node_id() {
        return LiveUses::Many;
    }
    let extent = context.order.extent(function.node_id());
    let mut outside = None;
    let mut has_inside = false;
    for &id in raw_uses {
        if is_removed(id) {
            continue;
        }
        let reference = semantic.reference(id);
        if node_in_extent(context.order, extent, reference.node) {
            if reference.symbol != Some(symbol)
                || !reference.flags.is_read_only()
                || ast.node_kind(reference.node) != NodeKind::IdentifierReference
            {
                return LiveUses::Many;
            }
            has_inside = true;
        } else {
            if outside.is_some() {
                return LiveUses::Many;
            }
            outside = Some(id);
        }
    }
    match (outside, has_inside) {
        (Some(id), true) => LiveUses::OneRecursive(id),
        (Some(id), false) => LiveUses::One(id),
        (None, _) => LiveUses::None,
    }
}

/// Whether `ident_node` resolves to a symbol that could declare a function or
/// an alias of one.
#[inline]
fn is_function_or_alias_ident(
    semantic: &Semantic<'_>,
    declarations: &Declarations,
    ident_node: NodeId,
) -> bool {
    semantic
        .reference_of(ident_node)
        .and_then(|id| semantic.reference(id).symbol)
        .is_some_and(|source| declarations.may_declare_function_or_alias(source))
}

/// Whether `expr` has any reachable branch (under `folded`) that is a
/// function, arrow function, or identifier referencing a potential function or
/// alias.
fn may_resolve_to_function(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    declarations: &Declarations,
    mut expr: Expr,
    depth: u8,
) -> bool {
    loop {
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(paren) => {
                expr = paren.expression(ast);
            }
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => return true,
            ExprData::IdentifierReference(_) => {
                return is_function_or_alias_ident(semantic, declarations, expr.node_id());
            }
            ExprData::LogicalExpression(logical) => {
                expr = logical.right(ast);
            }
            ExprData::ConditionalExpression(cond) => {
                if depth >= 16 {
                    return true;
                }
                return may_resolve_to_function(
                    ast,
                    semantic,
                    declarations,
                    cond.consequent(ast),
                    depth + 1,
                ) || may_resolve_to_function(
                    ast,
                    semantic,
                    declarations,
                    cond.alternate(ast),
                    depth + 1,
                );
            }
            _ => return false,
        }
    }
}

/// Pre-resolved declaration payload forwarded from `collect` to
/// `candidate_with_decl` to avoid redundant table lookups.
#[derive(Clone, Copy)]
enum KnownDecl {
    Function(Function),
    Declarator(Declarator),
    Lookup,
}

/// Fast check on a `Declarations::symbol_decls` entry for whether `symbol` is
/// a local binding declared once that may name a function.
///
/// The caller has already checked `context.in_function.contains(symbol)` and
/// `!context.semantic.uses(symbol).is_empty()`.
fn match_function_like_decl(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    declarations: &Declarations,
    symbol: SymbolId,
    decl: FunctionLikeDecl,
) -> Option<(SymbolFlags, Declaration, KnownDecl)> {
    let semantic = context.semantic;
    match decl {
        FunctionLikeDecl::Function(recorded, function) => {
            let flags = semantic.symbol_flags(symbol);
            if !flags.contains(SymbolFlags::FUNCTION)
                || is_special_binding_name(ast, semantic, symbol)
            {
                return None;
            }
            let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
            (declaration.node == recorded && semantic.declarations(symbol).len() == 1).then_some((
                flags,
                declaration,
                KnownDecl::Function(function),
            ))
        }
        FunctionLikeDecl::FuncDeclarator(recorded, declarator) => {
            match_var_declarator(ast, context, symbol, recorded, declarator)
        }
        FunctionLikeDecl::Declarator(recorded, declarator) => {
            let init = declarator.init?;
            let matches_init = match ast.node_kind(init.node_id()) {
                NodeKind::Function | NodeKind::ArrowFunctionExpression => true,
                NodeKind::IdentifierReference => {
                    is_function_or_alias_ident(semantic, declarations, init.node_id())
                }
                _ => {
                    may_resolve_to_function(ast, semantic, declarations, init, 0) && {
                        let resolved = folded(ast, context, init);
                        match ast.expr_data(resolved) {
                            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => true,
                            ExprData::IdentifierReference(_) => is_function_or_alias_ident(
                                semantic,
                                declarations,
                                resolved.node_id(),
                            ),
                            _ => false,
                        }
                    }
                }
            };
            if !matches_init {
                return None;
            }
            match_var_declarator(ast, context, symbol, recorded, declarator)
        }
        FunctionLikeDecl::Overflow => {
            if semantic.declarations(symbol).len() != 1 {
                return None;
            }
            let flags = semantic.symbol_flags(symbol);
            may_name_function(ast, context, declarations, symbol, flags).then(|| {
                let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
                (flags, declaration, KnownDecl::Lookup)
            })
        }
    }
}

#[inline]
fn match_var_declarator(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    symbol: SymbolId,
    recorded: NodeId,
    declarator: Declarator,
) -> Option<(SymbolFlags, Declaration, KnownDecl)> {
    let semantic = context.semantic;
    let flags = semantic.symbol_flags(symbol);
    if flags.contains(SymbolFlags::FUNCTION)
        || !flags.intersects(
            SymbolFlags::FUNCTION_SCOPED_VAR
                | SymbolFlags::BLOCK_SCOPED_VAR
                | SymbolFlags::CONST_VAR,
        )
        || is_special_binding_name(ast, semantic, symbol)
    {
        return None;
    }
    let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
    (declaration.node == recorded && semantic.declarations(symbol).len() == 1).then_some((
        flags,
        declaration,
        KnownDecl::Declarator(declarator),
    ))
}

#[inline]
fn is_special_binding_name(ast: &Ast<'_>, semantic: &Semantic<'_>, symbol: SymbolId) -> bool {
    // `arguments` can also name the arguments object, and a value in place
    // of `__proto__` in `{ __proto__ }` sets the prototype.
    let name = semantic.symbol_name(symbol);
    name.len() == 9 && matches!(ast.get_wtf8(name).as_bytes(), b"arguments" | b"__proto__")
}

/// Whether `symbol` is a local binding that is declared once and may name
/// a function.
fn may_name_function(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    declarations: &Declarations,
    symbol: SymbolId,
    flags: SymbolFlags,
) -> bool {
    let semantic = context.semantic;
    if !flags.intersects(
        SymbolFlags::FUNCTION
            | SymbolFlags::FUNCTION_SCOPED_VAR
            | SymbolFlags::BLOCK_SCOPED_VAR
            | SymbolFlags::CONST_VAR,
    ) || !context.in_function.contains(symbol)
        || semantic.uses(symbol).is_empty()
        || is_special_binding_name(ast, semantic, symbol)
    {
        return false;
    }
    let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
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

/// Whether a binding names a function that may move to its use.
enum Found {
    Candidate(Candidate),
    /// The use is a call annotated with `/*@__NOINLINE__*/`, so the
    /// function does not move, also not to the initializer of an alias.
    Kept(Expr),
    Never,
    /// The use, which is in a nested function or class, and its declaration's
    /// enclosing execution container when only `Boundary::None` applies.
    Nested(NodeId, Option<NodeId>),
    /// A recursive function declaration whose callee use is in a nested
    /// function or class only because its own self-references expose its
    /// identity; dead code could still remove those self-references.
    /// `container` is the declaration's enclosing execution container, as in
    /// `Nested`.
    NestedRecursive {
        use_node: NodeId,
        container: Option<NodeId>,
        waits_on_alias: bool,
    },
    /// The binding is an alias of a function whose binding has more than
    /// one use left.
    NotYet,
}

/// The candidate for the function that `symbol` names, if `use_id` is its
/// only use outside removed code, and every check that does not depend on
/// other moves passes.
#[expect(clippy::too_many_arguments)]
fn candidate_with_decl(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    declarations: &Declarations,
    loops: &Loops,
    decl_scope_cache: &mut Option<(ScopeId, Extent)>,
    await_slot: &mut Option<Option<usize>>,
    between_scopes: &mut Vec<ScopeId>,
    live: &impl Fn(SymbolId) -> LiveUses,
    symbol: SymbolId,
    flags: SymbolFlags,
    declaration: Declaration,
    known_decl: KnownDecl,
    use_id: ReferenceId,
    recursive: bool,
) -> Found {
    let semantic = context.semantic;
    let reference = semantic.reference(use_id);
    if reference.symbol != Some(symbol)
        || !reference.flags.is_read_only()
        || ast.node_kind(reference.node) != NodeKind::IdentifierReference
    {
        return Found::Never;
    }
    let ResolvedFunction {
        function,
        declarator,
        source,
        recursive_symbol,
    } = match function_of_resolved(
        ast,
        context,
        declarations,
        live,
        symbol,
        flags,
        declaration,
        known_decl,
        recursive,
        0,
    ) {
        Ok(found) => found,
        Err(found) => return found,
    };
    let extent = context.order.extent(function.node_id());
    let use_start = context.order.start(reference.node);
    let use_extent = Extent {
        start: use_start,
        end: use_start + u32::from(use_start != 0),
    };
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
    let own_scope = semantic.scope_of(function.node_id());
    let own_strict =
        own_scope.is_some_and(|scope| semantic.scope(scope).flags.contains(ScopeFlags::STRICT));
    let is_recursive = recursive_symbol.is_some();
    // An arrow function shares `this`, `arguments`, and `super` with the
    // enclosing function. A function used as a value must stay in a
    // function that creates it once, and so must a called function that can
    // see its own identity through its name or `arguments.callee`.
    let (arrow_params, exposes, boundary) = match ast.expr_data(function) {
        ExprData::Function(func) if declarator.is_none() => {
            let exposes = callee
                && (func.generator(ast)
                    || (!own_strict && context.own_arguments.contains(func.node_id())));
            let boundary = if callee && !exposes && !is_recursive {
                Boundary::Any
            } else {
                Boundary::None
            };
            (None, exposes, boundary)
        }
        ExprData::ArrowFunctionExpression(arrow) => (
            Some(arrow.params(ast)),
            false,
            if callee {
                Boundary::Arrow
            } else {
                Boundary::None
            },
        ),
        ExprData::Function(func) => {
            let exposes =
                callee && exposes_identity(ast, semantic, context.own_arguments, func, own_strict);
            let boundary = if callee && !exposes && !is_recursive {
                Boundary::Any
            } else {
                Boundary::None
            };
            (None, exposes, boundary)
        }
        _ => (None, false, Boundary::None),
    };
    let between_start = between_scopes.len();
    if reference.scope != declaration.scope
        && !scopes_between(
            ast,
            semantic,
            reference.scope,
            declaration.scope,
            boundary,
            between_scopes,
        )
    {
        between_scopes.truncate(between_start);
        // `Boundary::Arrow` can cross arrow functions (including regular
        // functions later rewritten to arrows), so keep it unconditionally
        // blocked. `Boundary::None` never crosses any function, class, or
        // static block, so staying nested inside another container preserves
        // idempotency.
        let container = (boundary == Boundary::None)
            .then(|| super::reduce::enclosing_container(semantic, declaration.scope))
            .flatten();
        if is_recursive && callee && arrow_params.is_none() && !exposes {
            return Found::NestedRecursive {
                use_node: reference.node,
                container,
                waits_on_alias: source.is_some(),
            };
        }
        return Found::Nested(reference.node, container);
    }
    // The function would become strict code.
    if !own_strict
        && semantic
            .scope(reference.scope)
            .flags
            .contains(ScopeFlags::STRICT)
    {
        between_scopes.truncate(between_start);
        return Found::Never;
    }
    // `delete f` is false for a binding, and true for a function.
    if !callee && declarations.deleted.contains(reference.node) {
        between_scopes.truncate(between_start);
        return Found::Never;
    }
    // `await` in the parameters of an arrow function is an operator when the
    // enclosing function is async.
    let await_params = match arrow_params {
        Some(formal) if !formal.items(ast).is_empty() || formal.rest(ast).is_some() => {
            let slot = *await_slot.get_or_insert_with(|| {
                context
                    .renames
                    .names
                    .iter()
                    .position(|&name| name.len() == 5 && ast.get_utf8(name) == "await")
            });
            params_have_await(ast, context, formal, slot)
        }
        _ => false,
    };
    if await_params
        && awaits_at(
            ast,
            context,
            &between_scopes[between_start..],
            use_extent,
            &|_| false,
        )
    {
        between_scopes.truncate(between_start);
        return Found::Never;
    }
    if let Some(own) = own_scope {
        scopes_left(
            semantic,
            own,
            reference.scope,
            declaration.scope,
            between_scopes,
        );
    }
    // A private name resolves to the innermost class that declares it, so
    // the function must not move into another class. When the program has no
    // private names, `crosses_class` is never inspected.
    let (crosses_class, private) = if declarations.has_private_names() {
        let crosses_class = between_scopes[between_start..]
            .iter()
            .any(|&scope| semantic.scope(scope).kind == ScopeKind::Class);
        let private = declarations.has_private_name(extent);
        if crosses_class && private {
            between_scopes.truncate(between_start);
            return Found::Never;
        }
        (crosses_class, private)
    } else {
        (false, false)
    };
    // A use in a loop would create a function object, and use it as a
    // value, each time it runs.
    if !loops.is_empty() {
        let decl_scope_extent = match *decl_scope_cache {
            Some((cached_scope, cached_extent)) if cached_scope == declaration.scope => {
                cached_extent
            }
            _ => {
                let scope_node = semantic.scope(declaration.scope).node;
                let scope_extent = context.order.extent(scope_node);
                *decl_scope_cache = Some((declaration.scope, scope_extent));
                scope_extent
            }
        };
        if loops.holds(decl_scope_extent, use_extent) {
            between_scopes.truncate(between_start);
            return Found::Never;
        }
    }
    let between_len = (between_scopes.len() - between_start) as u32;
    Found::Candidate(Candidate {
        symbol,
        function,
        binding: declaration.node,
        declarator: declarator.map(|declarator| declarator.extent),
        source,
        scope: declaration.scope,
        own_scope,
        extent,
        use_id,
        use_node: reference.node,
        use_scope: reference.scope,
        use_start,
        between_start: between_start as u32,
        between_len,
        crosses_class,
        private,
        await_params,
        recursive_symbol,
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
    function: Function,
    strict: bool,
) -> bool {
    let named = function.function_type(ast) == FunctionType::FunctionExpression
        && function.id(ast).is_some_and(|binding| {
            semantic
                .symbol_of(binding.node_id())
                .is_none_or(|symbol| !semantic.uses(symbol).is_empty())
        });
    named || function.generator(ast) || !strict && own_arguments.contains(function.node_id())
}

/// Whether a binding at `node` prints as `await`.
#[inline]
fn binding_prints_as_await(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    renames: &Renames,
    await_slot: Option<usize>,
    node: NodeId,
) -> bool {
    let Some(symbol) = semantic.symbol_of(node) else {
        return false;
    };
    let sym_slot = renames.symbol_slot(symbol);
    match await_slot {
        None => {
            sym_slot.is_none() && {
                let name = semantic.symbol_name(symbol);
                name.len() == 5 && ast.get_wtf8(name).as_bytes() == b"await"
            }
        }
        Some(slot) => match sym_slot {
            Some(sym_slot) => sym_slot == slot,
            None => {
                let name = semantic.symbol_name(symbol);
                name.len() == 5 && ast.get_wtf8(name).as_bytes() == b"await"
            }
        },
    }
}

/// Whether a reference at `node` prints as `await`.
#[inline]
fn reference_prints_as_await(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    renames: &Renames,
    await_slot: Option<usize>,
    node: NodeId,
) -> bool {
    let Some(id) = semantic.reference_of(node) else {
        return false;
    };
    let reference = semantic.reference(id);
    let is_await_name = || {
        let name = semantic.reference_names()[id];
        name.len() == 5 && ast.get_utf8(name).as_bytes() == b"await"
    };
    match await_slot {
        None => {
            is_await_name()
                && reference
                    .symbol
                    .is_none_or(|symbol| renames.symbol_slot(symbol).is_none())
        }
        Some(slot) => match reference
            .symbol
            .and_then(|symbol| renames.symbol_slot(symbol))
        {
            Some(node_slot) => node_slot == slot,
            None => is_await_name(),
        },
    }
}

/// Whether `formal` contains any reference or binding printed as `await`.
fn params_have_await(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    formal: FormalParameters,
    await_slot: Option<usize>,
) -> bool {
    let (semantic, renames) = (context.semantic, context.renames);
    let mut complex = false;
    for id in formal.items(ast).iter() {
        let item = ast.get_node_in_sub_range(id);
        match ast.formal_parameter_item_data(item) {
            FormalParameterItemData::FormalParameter(parameter)
                if parameter.initializer(ast).is_none() && parameter.decorators(ast).is_empty() =>
            {
                match ast.formal_parameter_pattern_data(parameter.pattern(ast)) {
                    FormalParameterPatternData::BindingIdentifier(binding) => {
                        if binding_prints_as_await(
                            ast,
                            semantic,
                            renames,
                            await_slot,
                            binding.node_id(),
                        ) {
                            return true;
                        }
                    }
                    _ => {
                        complex = true;
                        break;
                    }
                }
            }
            _ => {
                complex = true;
                break;
            }
        }
    }
    if !complex && let Some(rest) = formal.rest(ast) {
        if rest.decorators(ast).is_empty()
            && let FormalParameterPatternData::BindingIdentifier(binding) =
                ast.formal_parameter_pattern_data(rest.argument(ast))
        {
            if binding_prints_as_await(ast, semantic, renames, await_slot, binding.node_id()) {
                return true;
            }
        } else {
            complex = true;
        }
    }
    if !complex {
        return false;
    }
    struct AwaitParamFinder<'a, 'b> {
        ast: &'b Ast<'a>,
        semantic: &'b Semantic<'a>,
        renames: &'b Renames,
        await_slot: Option<usize>,
        found: bool,
    }
    impl<'a> Visit<'a> for AwaitParamFinder<'a, '_> {
        const VISIT_TS_TYPES: bool = false;

        fn ast(&self) -> &Ast<'a> {
            self.ast
        }

        #[inline]
        fn visit_binding_identifier(&mut self, node: BindingIdentifier) {
            if !self.found
                && binding_prints_as_await(
                    self.ast,
                    self.semantic,
                    self.renames,
                    self.await_slot,
                    node.node_id(),
                )
            {
                self.found = true;
            }
        }

        #[inline]
        fn visit_identifier_reference(&mut self, node: IdentifierReference) {
            if !self.found
                && reference_prints_as_await(
                    self.ast,
                    self.semantic,
                    self.renames,
                    self.await_slot,
                    node.node_id(),
                )
            {
                self.found = true;
            }
        }

        #[inline]
        fn visit_jsx_identifier(&mut self, node: JsxIdentifier) {
            if !self.found
                && reference_prints_as_await(
                    self.ast,
                    self.semantic,
                    self.renames,
                    self.await_slot,
                    node.node_id(),
                )
            {
                self.found = true;
            }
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
    }
    let mut finder = AwaitParamFinder {
        ast,
        semantic,
        renames,
        await_slot,
        found: false,
    };
    formal.visit_with(&mut finder);
    finder.found
}

/// The function that a candidate binding resolves to.
struct ResolvedFunction {
    function: Expr,
    declarator: Option<Declarator>,
    source: Option<SymbolId>,
    recursive_symbol: Option<SymbolId>,
}

/// The function that `symbol` names, the declarator that holds it, the
/// binding whose only use initializes `symbol` when `symbol` is an alias, and
/// the recursive function declaration symbol if it has live self-references.
#[expect(clippy::too_many_arguments)]
fn function_of_resolved(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    declarations: &Declarations,
    live: &impl Fn(SymbolId) -> LiveUses,
    symbol: SymbolId,
    flags: SymbolFlags,
    declaration: Declaration,
    known_decl: KnownDecl,
    recursive: bool,
    depth: u32,
) -> Result<ResolvedFunction, Found> {
    let semantic = context.semantic;
    let scope = declaration.scope;
    if flags.contains(SymbolFlags::FUNCTION) {
        if flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION) {
            return Err(Found::Never);
        }
        let function = match known_decl {
            KnownDecl::Function(function) => function,
            KnownDecl::Lookup => declarations
                .function(symbol, declaration.node)
                .ok_or(Found::Never)?,
            KnownDecl::Declarator(_) => return Err(Found::Never),
        };
        // A function in a block can also bind a name in the function scope.
        // The name of a function that is the body of an `if` is declared in
        // the function's own scope. Like unused declarations, only functions
        // of a function's own scope or of the program are removed.
        let scope = semantic.scope(scope);
        if !is_function_home(scope.kind) || scope.node == function.node_id() {
            return Err(Found::Never);
        }
        return Ok(ResolvedFunction {
            function: Expr::Function(function),
            declarator: None,
            source: None,
            recursive_symbol: recursive.then_some(symbol),
        });
    }
    let declarator = match known_decl {
        KnownDecl::Declarator(declarator) => declarator,
        KnownDecl::Lookup => declarations
            .statement(symbol, declaration.node)
            .ok_or(Found::Never)?,
        KnownDecl::Function(_) => return Err(Found::Never),
    };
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
                && !declarations.blocks_function(ast, semantic.symbol_name(symbol))
        }
        _ => false,
    };
    if !dominates {
        return Err(Found::Never);
    }
    let declarator = Some(declarator);
    match ast.expr_data(init) {
        ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => Ok(ResolvedFunction {
            function: init,
            declarator,
            source: None,
            recursive_symbol: None,
        }),
        // An alias of a function whose only use is this initializer.
        ExprData::IdentifierReference(_) if depth < 8 => {
            let reference = semantic.reference_of(init.node_id()).ok_or(Found::Never)?;
            let Some(source) = semantic.reference(reference).symbol else {
                return Err(Found::Never);
            };
            let source_recursive = match live(source) {
                LiveUses::One(id) if id == reference => false,
                LiveUses::OneRecursive(id) if id == reference => true,
                LiveUses::Many => {
                    if !declarations.may_declare_function_or_alias(source) {
                        return Err(Found::Never);
                    }
                    return Err(Found::NotYet);
                }
                _ => return Err(Found::Never),
            };
            let source_flags = semantic.symbol_flags(source);
            let source_decl = semantic.declaration(semantic.symbol_declaration(source));
            let resolved = function_of_resolved(
                ast,
                context,
                declarations,
                live,
                source,
                source_flags,
                source_decl,
                KnownDecl::Lookup,
                source_recursive,
                depth + 1,
            )?;
            Ok(ResolvedFunction {
                function: resolved.function,
                declarator,
                source: Some(source),
                recursive_symbol: resolved.recursive_symbol,
            })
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
            let node = expr.node_id();
            context
                .globals_filter
                .contains(node)
                .then(|| context.globals.get(&node).map(|c| c.value(ast)))
                .flatten()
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

/// Appends to `scopes` the scopes from `inner` up to `outer`, excluding
/// `outer`, returning `false` when a scope is a boundary that the move may not
/// cross.
fn scopes_between(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    inner: ScopeId,
    outer: ScopeId,
    boundary: Boundary,
    scopes: &mut Vec<ScopeId>,
) -> bool {
    let mut current = inner;
    while current != outer {
        let scope = semantic.scope(current);
        match scope.kind {
            ScopeKind::Block => {
                scopes.push(current);
            }
            ScopeKind::Function | ScopeKind::FunctionBody => {
                let allowed = match boundary {
                    Boundary::Any => true,
                    Boundary::Arrow => {
                        let function = match scope.kind {
                            ScopeKind::FunctionBody => {
                                let Some(parent) = scope.parent else {
                                    return false;
                                };
                                semantic.scope(parent).node
                            }
                            _ => scope.node,
                        };
                        ast.node_kind(function) == NodeKind::ArrowFunctionExpression
                    }
                    Boundary::None => false,
                };
                if !allowed {
                    return false;
                }
                scopes.push(current);
            }
            ScopeKind::Class | ScopeKind::StaticBlock => {
                if boundary != Boundary::Any {
                    return false;
                }
                scopes.push(current);
            }
            _ => return false,
        }
        let Some(parent) = scope.parent else {
            return false;
        };
        current = parent;
    }
    true
}

/// Adds to `scopes` the scopes that hold `own` but not the scope
/// `use_scope`, innermost first. A function that moves to the use leaves
/// them, so it can no longer read their bindings. A `var` declarator in a
/// block that declares `let`, `const`, or `class` holds a function in such
/// a scope.
fn scopes_left(
    semantic: &Semantic<'_>,
    own: ScopeId,
    use_scope: ScopeId,
    declaration_scope: ScopeId,
    scopes: &mut Vec<ScopeId>,
) {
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
    recursive_symbols: IdSet<SymbolId>,
    recursive_count: usize,
    removed_count: usize,
    valid: bool,
    still_shadowed: bool,
    blocked_by_order: bool,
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

    fn find_live(&self, removed: &impl Fn(SymbolId) -> bool) -> Option<SymbolId> {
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
    Map(Box<FxHashMap<&'a [u8], ScopeBindings>>),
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

const SORT_PROBE_THRESHOLD: u8 = 8;

struct ScopeEntry<'a> {
    /// Bitmask of bound slots `< 128`.
    slot_mask: [u64; 2],
    /// Bitmask of printed-name lengths for all bindings in this scope.
    len_mask: u64,
    /// Bitmask of printed-name lengths for unslotted bindings only.
    unslotted_len_mask: u64,
    /// Range `slot_start..slot_start + slot_len` inside `ScopeCache::slots`.
    /// Slices longer than `SMALL_SCOPE_LIMIT` are sorted lazily once probed
    /// `SORT_PROBE_THRESHOLD` times.
    slot_start: u32,
    slot_len: u32,
    has_high_slot: bool,
    sorted: bool,
    probes: u8,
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
        &mut self,
        slots: &mut [(u32, SymbolId)],
        slot: u32,
        removed: &impl Fn(SymbolId) -> bool,
    ) -> Option<SymbolId> {
        if !self.may_contain_slot(slot) {
            return None;
        }
        let start = self.slot_start as usize;
        let len = self.slot_len as usize;
        let slice = &mut slots[start..start + len];
        if len <= SMALL_SCOPE_LIMIT {
            return slice
                .iter()
                .find_map(|&(s, symbol)| (s == slot && !removed(symbol)).then_some(symbol));
        }
        if !self.sorted {
            if self.probes < SORT_PROBE_THRESHOLD {
                self.probes += 1;
                return slice
                    .iter()
                    .find_map(|&(s, symbol)| (s == slot && !removed(symbol)).then_some(symbol));
            }
            slice.sort_unstable_by_key(|&(s, _)| s);
            self.sorted = true;
        }
        let pos = slice.partition_point(|&(s, _)| s < slot);
        slice[pos..]
            .iter()
            .take_while(|&&(s, _)| s == slot)
            .find_map(|&(_, symbol)| (!removed(symbol)).then_some(symbol))
    }

    fn find_live_unslotted(
        &self,
        name: &[u8],
        removed: &impl Fn(SymbolId) -> bool,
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
    /// Leading prefix length of `renames.names` whose entries all have byte
    /// length 1, computed lazily once so `get_or_insert` avoids indexing
    /// `renames.names` for 1-byte mangled slots while keeping `len_mask` exact.
    len1_prefix: Option<u32>,
    /// Lazily built reverse lookup from mangled name bytes to slot index,
    /// populated only when an unrenamed binding or candidate unrenamed
    /// reference can collide with a mangled name.
    name_to_slot: Option<Box<RenameLookup<'a>>>,
}

impl<'a> ScopeCache<'a> {
    fn new(scope_count: usize, candidate_count: usize) -> Self {
        let entry_cap = if candidate_count > 64 {
            candidate_count.min(scope_count)
        } else {
            0
        };
        Self {
            index: if scope_count == 0 {
                Vec::new()
            } else {
                vec![UNBUILT_SCOPE; scope_count]
            },
            entries: Vec::with_capacity(entry_cap),
            slots: Vec::with_capacity(entry_cap * 4),
            len1_prefix: None,
            name_to_slot: None,
        }
    }

    #[cold]
    #[inline(never)]
    #[expect(clippy::too_many_arguments)]
    fn record_unslotted<'ast: 'a>(
        &mut self,
        ast: &Ast<'ast>,
        semantic: &Semantic<'_>,
        renames: &'a Renames,
        symbol: SymbolId,
        slot_mask: &mut [u64; 2],
        has_high_slot: &mut bool,
        len_mask: &mut u64,
        unslotted_len_mask: &mut u64,
        unslotted_single: &mut Option<(&'a [u8], ScopeBindings)>,
        unslotted_map: &mut Option<FxHashMap<&'a [u8], ScopeBindings>>,
    ) {
        let original = ast.get_wtf8(semantic.symbol_name(symbol)).as_bytes();
        let len_bit = 1u64 << original.len().min(63);
        if !renames.names.is_empty() {
            let lookup = self
                .name_to_slot
                .get_or_insert_with(|| Box::new(RenameLookup::new(ast, renames)));
            if (lookup.len_mask & len_bit) != 0
                && let Some(&slot) = lookup.map.get(original)
            {
                if slot < 128 {
                    slot_mask[(slot >> 6) as usize] |= 1u64 << (slot & 63);
                } else {
                    *has_high_slot = true;
                }
                *len_mask |= len_bit;
                self.slots.push((slot, symbol));
                return;
            }
        }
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
        let mut bindings = semantic.bindings(scope);
        // The name of a function expression (or sloppy Annex B `if`-body
        // function) is bound in the function's scope, and only a parameter or
        // declaration with the same name can hide it from `bindings`, so an
        // empty scope cannot have a hidden own name.
        let Some(first_symbol) = bindings.next() else {
            self.index[idx] = EMPTY_SCOPE;
            return None;
        };
        let len1_prefix = *self.len1_prefix.get_or_insert_with(|| {
            renames
                .names
                .iter()
                .position(|name| name.len() != 1)
                .unwrap_or(renames.names.len()) as u32
        });
        let mut slot_mask = [0u64; 2];
        let mut has_high_slot = false;
        let mut len_mask = 0u64;
        let mut unslotted_len_mask = 0u64;
        let slot_start = self.slots.len();
        let mut unslotted_single: Option<(&'a [u8], ScopeBindings)> = None;
        let mut unslotted_map: Option<FxHashMap<&'a [u8], ScopeBindings>> = None;
        for symbol in std::iter::once(first_symbol).chain(bindings) {
            // Every mangled symbol's declarations carry its exact symbol slot
            // (linked Annex B symbols are never mangled).
            if let Some(slot) = renames.symbol_slot(symbol) {
                let slot = slot as u32;
                if slot < 128 {
                    slot_mask[(slot >> 6) as usize] |= 1u64 << (slot & 63);
                } else {
                    has_high_slot = true;
                }
                if slot < len1_prefix {
                    len_mask |= 1u64 << 1;
                } else {
                    len_mask |= 1u64 << renames.names[slot as usize].len().min(63);
                }
                self.slots.push((slot, symbol));
            } else {
                self.record_unslotted(
                    ast,
                    semantic,
                    renames,
                    symbol,
                    &mut slot_mask,
                    &mut has_high_slot,
                    &mut len_mask,
                    &mut unslotted_len_mask,
                    &mut unslotted_single,
                    &mut unslotted_map,
                );
            }
        }
        let scope_data = semantic.scope(scope);
        if scope_data.kind == ScopeKind::Function
            && ast.node_kind(scope_data.node) == NodeKind::Function
            && let NodeKindData::Function(function) = ast.kind_data(scope_data.node)
            && let Some(binding) = function.id(ast)
        {
            let may_bind_in_own_scope = function.function_type(ast)
                == FunctionType::FunctionExpression
                || (!function.generator(ast)
                    && !function.r#async(ast)
                    && scope_data.parent.is_some_and(|parent| {
                        !semantic.scope(parent).flags.contains(ScopeFlags::STRICT)
                    }));
            if may_bind_in_own_scope
                && let Some(symbol) = semantic
                    .symbol_of(binding.node_id())
                    .filter(|&symbol| semantic.scope_of_symbol(symbol) == scope)
            {
                if let Some(slot) = renames.symbol_slot(symbol) {
                    let slot = slot as u32;
                    if slot < 128 {
                        slot_mask[(slot >> 6) as usize] |= 1u64 << (slot & 63);
                    } else {
                        has_high_slot = true;
                    }
                    if slot < len1_prefix {
                        len_mask |= 1u64 << 1;
                    } else {
                        len_mask |= 1u64 << renames.names[slot as usize].len().min(63);
                    }
                    self.slots.push((slot, symbol));
                } else {
                    self.record_unslotted(
                        ast,
                        semantic,
                        renames,
                        symbol,
                        &mut slot_mask,
                        &mut has_high_slot,
                        &mut len_mask,
                        &mut unslotted_len_mask,
                        &mut unslotted_single,
                        &mut unslotted_map,
                    );
                }
            }
        }
        let slot_len = self.slots.len() - slot_start;
        let unslotted = if let Some(map) = unslotted_map {
            UnslottedBindings::Map(Box::new(map))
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
            sorted: slot_len <= SMALL_SCOPE_LIMIT,
            probes: 0,
            unslotted,
        });
        self.index[idx] = entry_idx;
        Some(entry_idx)
    }
}

const REF_BLOCK_SHIFT: usize = 7;
const REF_BLOCK_SIZE: usize = 1 << REF_BLOCK_SHIFT;

/// All references, ordered by tree position.
enum SortedReferences {
    /// `semantic.iter_references()` is already sorted by tree position and
    /// densely indexed `0..len`, so `starts[i]` corresponds to
    /// `ReferenceId::from_usize(i)`. `blocks[k] == starts[k << REF_BLOCK_SHIFT]`
    /// keeps the outer binary search in L1 cache.
    InOrder { starts: Vec<u32>, blocks: Vec<u32> },
    /// Fallback when references are out of tree order or sparse.
    Sorted {
        refs: Vec<(u32, ReferenceId)>,
        blocks: Vec<u32>,
    },
}

impl SortedReferences {
    fn new(order: &super::order::TreeOrder, semantic: &Semantic<'_>) -> Self {
        let count = semantic.iter_references().size_hint().1.unwrap_or(0);
        let node_starts = order.node_starts();
        let mut starts = Vec::with_capacity(count);
        let mut blocks = Vec::with_capacity(count.div_ceil(REF_BLOCK_SIZE));
        let mut in_order = true;
        let mut prev = 0;
        for entry in semantic.iter_references() {
            let raw = node_starts
                .get(entry.reference.node.index())
                .copied()
                .unwrap_or(0);
            let start = order.resolve_start(raw);
            let idx = starts.len();
            if start < prev || entry.id.index() != idx {
                in_order = false;
                break;
            }
            if (idx & (REF_BLOCK_SIZE - 1)) == 0 {
                blocks.push(start);
            }
            prev = start;
            starts.push(start);
        }
        if in_order {
            return Self::InOrder { starts, blocks };
        }
        let mut refs = Vec::with_capacity(count);
        for entry in semantic.iter_references() {
            let raw = node_starts
                .get(entry.reference.node.index())
                .copied()
                .unwrap_or(0);
            refs.push((order.resolve_start(raw), entry.id));
        }
        refs.sort_unstable_by_key(|entry| entry.0);
        blocks.clear();
        blocks.extend(refs.iter().step_by(REF_BLOCK_SIZE).map(|&(start, _)| start));
        Self::Sorted { refs, blocks }
    }

    #[inline]
    fn reference_id(&self, index: usize) -> ReferenceId {
        match self {
            Self::InOrder { .. } => ReferenceId::from_usize(index),
            Self::Sorted { refs, .. } => refs[index].1,
        }
    }

    #[inline]
    fn partition_start(&self, start: u32) -> usize {
        match self {
            Self::InOrder { starts, blocks } => {
                let block = blocks.partition_point(|&s| s < start);
                if block == 0 {
                    return 0;
                }
                let lo = (block - 1) << REF_BLOCK_SHIFT;
                let hi = (block << REF_BLOCK_SHIFT).min(starts.len());
                lo + starts[lo..hi].partition_point(|&s| s < start)
            }
            Self::Sorted { refs, blocks } => {
                let block = blocks.partition_point(|&s| s < start);
                if block == 0 {
                    return 0;
                }
                let lo = (block - 1) << REF_BLOCK_SHIFT;
                let hi = (block << REF_BLOCK_SHIFT).min(refs.len());
                lo + refs[lo..hi].partition_point(|&(s, _)| s < start)
            }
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
            Self::InOrder { starts, .. } => {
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
            Self::Sorted { refs, .. } => {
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

/// Reusable state for `MovedFunctions::decide`'s shadow analysis across rounds
/// and repeated `decide` calls.
struct ShadowContext<'a> {
    /// All references, by tree position.
    references: SortedReferences,
    /// Packed `((use_start as u64) << 32) | (candidate_index as u64)`
    /// sorted ascending by `use_start`.
    by_use: Vec<u64>,
    /// The `visit_stamp` that last visited each candidate.
    visited: Vec<u32>,
    visit_stamp: u32,
    stack: Vec<(Extent, Option<ScopeId>, bool)>,
    extents: Vec<(Extent, Option<ScopeId>, bool)>,
    between_maps: Vec<u32>,
    scopes: ScopeCache<'a>,
}

impl<'a> ShadowContext<'a> {
    #[inline]
    fn pack_by_use(start: u32, index: usize) -> u64 {
        (u64::from(start) << 32) | (index as u64)
    }

    fn new(
        order: &super::order::TreeOrder,
        semantic: &Semantic<'_>,
        candidates: &[Candidate],
    ) -> Self {
        let references = SortedReferences::new(order, semantic);
        let mut by_use: Vec<u64> = candidates
            .iter()
            .enumerate()
            .map(|(index, candidate)| Self::pack_by_use(candidate.use_start, index))
            .collect();
        by_use.sort_unstable();
        let scope_count = if candidates.len() > 64 {
            semantic.scope_count()
        } else {
            0
        };
        Self {
            references,
            by_use,
            visited: vec![0; candidates.len()],
            visit_stamp: 0,
            stack: Vec::new(),
            extents: Vec::new(),
            between_maps: Vec::new(),
            scopes: ScopeCache::new(scope_count, candidates.len()),
        }
    }

    fn set_candidates(&mut self, candidates: &[Candidate]) {
        self.by_use.clear();
        self.by_use.extend(
            candidates
                .iter()
                .enumerate()
                .map(|(index, candidate)| Self::pack_by_use(candidate.use_start, index)),
        );
        self.by_use.sort_unstable();
        self.visited.resize(candidates.len(), 0);
    }

    #[inline]
    fn has_nested_candidate_use(&self, extent: Extent) -> bool {
        let key = u64::from(extent.start) << 32;
        let first = self.by_use.partition_point(|&entry| entry < key);
        self.by_use
            .get(first)
            .is_some_and(|&entry| ((entry >> 32) as u32) < extent.end)
    }

    fn collect_extents(
        &mut self,
        candidates: &[Candidate],
        root_extent: Extent,
        root_scope: Option<ScopeId>,
        moves: &impl Fn(usize) -> bool,
    ) {
        self.visit_stamp = self.visit_stamp.wrapping_add(1);
        if self.visit_stamp == 0 {
            self.visited.fill(0);
            self.visit_stamp = 1;
        }
        let stamp = self.visit_stamp;
        self.stack.clear();
        self.extents.clear();
        self.stack.push((root_extent, root_scope, true));
        // The extents whose references move with the candidate, and whether
        // the code of each moves with it: a nested candidate moves into the
        // moving code only when it moves.
        while let Some((extent, own_scope, moving)) = self.stack.pop() {
            self.extents.push((extent, own_scope, moving));
            let key = u64::from(extent.start) << 32;
            let first = self.by_use.partition_point(|&entry| entry < key);
            for &entry in &self.by_use[first..] {
                let start = (entry >> 32) as u32;
                if start >= extent.end {
                    break;
                }
                let nested = entry as u32 as usize;
                if self.visited[nested] != stamp {
                    let nested_candidate = &candidates[nested];
                    let nested_extent = nested_candidate.extent;
                    if !extent.contains(nested_extent) {
                        self.visited[nested] = stamp;
                        self.stack.push((
                            nested_extent,
                            nested_candidate.own_scope,
                            moving && moves(nested),
                        ));
                    }
                }
            }
        }
    }

    /// Updates `shadowed` for one round of move decisions, returning
    /// `(unshadowed, still_shadowed, shadows_changed)` where `unshadowed` is
    /// whether any candidate transitioned from `Some` to `None`,
    /// `still_shadowed` is whether any candidate remains `Some`, and
    /// `shadows_changed` is whether any entry of `shadowed` changed.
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
        removed: impl Fn(SymbolId) -> bool,
        replaced: impl Fn(ReferenceId) -> bool,
        moves: impl Fn(usize) -> bool,
        candidates: &[Candidate],
        between_scopes: &[ScopeId],
        first_round: bool,
        leaving_unchanged: bool,
        shadowed: &mut [Option<Shadow>],
    ) -> (bool, bool, bool) {
        let (semantic, renames, order) = (context.semantic, context.renames, context.order);
        let mut unshadowed = false;
        let mut still_shadowed = false;
        let mut shadows_changed = false;
        for (index, candidate) in candidates.iter().enumerate() {
            let resume = if first_round {
                None
            } else {
                match shadowed[index] {
                    Some(shadow) => Some(shadow),
                    None => continue,
                }
            };
            if candidate.between_len == 0 {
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
                    self.collect_extents(candidates, candidate.extent, candidate.own_scope, &moves);
                    extents_built = true;
                    if reference_is_shadowed(semantic, order, &self.extents, &replaced, ref_id) {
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
            for &scope in candidate.between(between_scopes) {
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
                    shadows_changed = true;
                }
                continue;
            }
            let single_buf = [(candidate.extent, candidate.own_scope, true)];
            let use_single_buf = !extents_built && !self.has_nested_candidate_use(candidate.extent);
            if !extents_built && !use_single_buf {
                self.collect_extents(candidates, candidate.extent, candidate.own_scope, &moves);
            }
            let references = &self.references;
            let extents: &[(Extent, Option<ScopeId>, bool)] = if use_single_buf {
                &single_buf
            } else {
                &self.extents
            };
            let between_maps = &self.between_maps;
            let scope_entries = &mut self.scopes.entries;
            let slots = &mut self.scopes.slots;
            let name_to_slot = &mut self.scopes.name_to_slot;
            let any_slotted = (any_slot_mask[0] | any_slot_mask[1]) != 0 || any_high_slots;
            // Extents are visited in the same order in each round.
            let first_extent = resume.map_or(0, |shadow| shadow.extent);
            let single_extent = extents.len() == 1;
            let candidate_scope = candidate.scope;
            let found = extents[first_extent..].iter().enumerate().find_map(
                |(offset, &(extent, extent_scope, _))| {
                    let extent_index = first_extent + offset;
                    let first = match resume {
                        Some(shadow) if shadow.extent == extent_index => shadow.reference,
                        _ => references.partition_start(extent.start),
                    };
                    // L1-resident direct-mapped cache of symbols already proved
                    // safe for `extent` (local to `extent`, excluded by the
                    // `between_maps` slot masks, or having no live blocker).
                    let mut safe_syms = [u32::MAX; 32];
                    references.find_in_range(first, extent.end, |reference_index, id| {
                        let reference = semantic.reference(id);
                        let sym = reference.symbol;
                        if let Some(symbol) = sym {
                            let sym_u32 = symbol.index() as u32;
                            if safe_syms[(sym_u32 & 31) as usize] == sym_u32 {
                                return None;
                            }
                        }
                        // Only a resolved reference of a renamed symbol is
                        // renamed, so its symbol has its slot.
                        let slot = sym.and_then(|symbol| renames.symbol_slot(symbol));
                        // Cheap pre-filter before inspecting declarations or
                        // scope entries.
                        let len_bit = if let Some(slot) = slot {
                            let slot = slot as u32;
                            if slot < 128 {
                                if any_slot_mask[(slot >> 6) as usize] & (1u64 << (slot & 63)) == 0
                                {
                                    let sym_u32 = sym.unwrap().index() as u32;
                                    safe_syms[(sym_u32 & 31) as usize] = sym_u32;
                                    return None;
                                }
                            } else if !any_high_slots {
                                let sym_u32 = sym.unwrap().index() as u32;
                                safe_syms[(sym_u32 & 31) as usize] = sym_u32;
                                return None;
                            }
                            0
                        } else {
                            let len_bit = 1u64 << semantic.reference_names()[id].len().min(63);
                            if any_len_mask & len_bit == 0 {
                                return None;
                            }
                            len_bit
                        };
                        // Fast path: if all declarations of this symbol lie
                        // within `extent`, then `extent` contains both the
                        // declarations and `reference`, so it is never shadowed.
                        if let Some(symbol) = sym {
                            let mut decls = semantic.declarations(symbol);
                            let is_local = if decls.len() == 1 {
                                let decl = decls.next().unwrap();
                                if decl.scope == reference.scope || Some(decl.scope) == extent_scope
                                {
                                    debug_assert!(extent.contains(order.extent(decl.node)));
                                    true
                                } else if single_extent && decl.scope == candidate_scope {
                                    debug_assert!(!extent.contains(order.extent(decl.node)));
                                    false
                                } else {
                                    node_in_extent(order, extent, decl.node)
                                }
                            } else {
                                decls.all(|decl| {
                                    if decl.scope == reference.scope
                                        || Some(decl.scope) == extent_scope
                                    {
                                        debug_assert!(extent.contains(order.extent(decl.node)));
                                        true
                                    } else {
                                        node_in_extent(order, extent, decl.node)
                                    }
                                })
                            };
                            if is_local {
                                let sym_u32 = symbol.index() as u32;
                                safe_syms[(sym_u32 & 31) as usize] = sym_u32;
                                return None;
                            }
                        }
                        let blocker = if let Some(slot) = slot {
                            let slot = slot as u32;
                            let Some(blocker) = between_maps.iter().find_map(|&map_idx| {
                                scope_entries[map_idx as usize]
                                    .find_live_slot(slots, slot, &removed)
                            }) else {
                                let sym_u32 = sym.unwrap().index() as u32;
                                safe_syms[(sym_u32 & 31) as usize] = sym_u32;
                                return None;
                            };
                            blocker
                        } else {
                            let name = ast.get_utf8(semantic.reference_names()[id]).as_bytes();
                            let slotted_hit = if any_slotted && !renames.names.is_empty() {
                                let lookup = name_to_slot.get_or_insert_with(|| {
                                    Box::new(RenameLookup::new(ast, renames))
                                });
                                ((lookup.len_mask & len_bit) != 0)
                                    .then(|| lookup.map.get(name).copied())
                                    .flatten()
                            } else {
                                None
                            };
                            if let Some(slot) = slotted_hit {
                                if slot < 128 {
                                    if any_slot_mask[(slot >> 6) as usize] & (1u64 << (slot & 63))
                                        == 0
                                    {
                                        return None;
                                    }
                                } else if !any_high_slots {
                                    return None;
                                }
                                between_maps.iter().find_map(|&map_idx| {
                                    scope_entries[map_idx as usize]
                                        .find_live_slot(slots, slot, &removed)
                                })?
                            } else {
                                if any_unslotted_len_mask & len_bit == 0 {
                                    return None;
                                }
                                between_maps.iter().find_map(|&map_idx| {
                                    let entry = &scope_entries[map_idx as usize];
                                    if entry.unslotted_len_mask & len_bit == 0 {
                                        return None;
                                    }
                                    entry.find_live_unslotted(name, &removed)
                                })?
                            }
                        };
                        let is_shadowed = if single_extent {
                            !replaced(id)
                        } else {
                            reference_is_shadowed(semantic, order, extents, &replaced, id)
                        };
                        is_shadowed.then_some(Shadow {
                            blocker,
                            extent: extent_index,
                            reference: reference_index,
                            single_extent,
                        })
                    })
                },
            );
            shadowed[index] = found;
            shadows_changed = true;
            if found.is_some() {
                still_shadowed = true;
            } else if resume.is_some() {
                unshadowed = true;
            }
        }
        (unshadowed, still_shadowed, shadows_changed)
    }
}

/// Whether a reference with a shadowed name is shadowed. A moved reference is
/// replaced, and a binding declared in moved code moves with it. A reference in
/// a nested function that stays sees the bindings of that function.
fn reference_is_shadowed(
    semantic: &Semantic<'_>,
    order: &super::order::TreeOrder,
    extents: &[(Extent, Option<ScopeId>, bool)],
    replaced: &impl Fn(ReferenceId) -> bool,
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
        extents.iter().any(|&(extent, _, moving)| {
            node_in_extent(order, extent, declaration.node) && (moving || extent.contains(position))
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

#[cfg(test)]
mod tests {
    use super::super::tests::{minify_script_stable, minify_stable, no_mangle};
    use crate::{CompressOptions, MinifierOptions};

    #[test]
    fn move_top_level_function_declarations() {
        let top_level = MinifierOptions {
            compress: Some(CompressOptions {
                top_level: true,
                ..CompressOptions::default()
            }),
            mangle: None,
        };

        let out = minify_script_stable("function f(){console.log(1)}f();", &top_level);
        assert_eq!(out, "console.log(1);");

        let out = minify_script_stable("function f(a){return a+1}console.log(f(2));", &top_level);
        assert_eq!(out, "console.log(3);");

        let out = minify_script_stable("function f(){return f}console.log(f());", &top_level);
        assert_eq!(out, "console.log(function f(){return f}());");

        let out = minify_script_stable("function f(){console.log(1)}f();", &no_mangle());
        assert_eq!(out, "function f(){console.log(1)}f();");
    }

    #[test]
    fn move_recursive_function_declarations() {
        let opts = no_mangle();
        let mangled = MinifierOptions::default();

        let out = minify_stable(
            "function m(ctx){function walk(x){return x?walk(x.next):x}ctx.s(['walk',walk])}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(ctx){ctx.s([\"walk\",function walk(x){return x&&walk(x.next)}])}"
        );

        let out = minify_stable(
            "function m(ctx){function walk(x){return x?walk(x.next):x}const exported=walk;ctx.s(['walk',exported])}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(ctx){ctx.s([\"walk\",function walk(x){return x&&walk(x.next)}])}"
        );

        let out = minify_stable(
            "function m(){function walk(a,b){return a?walk(a-1,1):b}return walk(2)}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){return function walk(a,b){return a?walk(a-1,1):b}(2)}"
        );

        let out = minify_stable(
            "function m(){function walk(a,b){return a?walk(a-1,1):b}const f=walk;return f(2)}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){return function walk(a,b){return a?walk(a-1,1):b}(2)}"
        );

        let out = minify_stable(
            "function m(){function walk(a,unused){return a?walk(a-1,1):a}const f=walk;return f(2,3)}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){return function walk(a,unused){return a&&walk(a-1)}(2)}"
        );

        let out = minify_stable(
            "function m(ctx){function walk(x){if(false)walk(x);return x+1}ctx.s(['walk',walk])}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(ctx){ctx.s([\"walk\",function(x){return x+1}])}"
        );

        let out = minify_stable(
            "function m(){function walk(x){if(false)walk(x);return x+1}return function(){return walk(1)}}",
            &opts,
        );
        assert_eq!(out, "function m(){return function(){return 2}}");

        let out = minify_stable(
            "function m(ctx){function walk(x){let y=x.v;return x.next?y+walk(x.next):y}ctx.s(['walk',walk])}",
            &mangled,
        );
        assert!(
            out.contains("function e(")
                || out.contains("function n(")
                || out.contains("function t(")
        );
        assert!(!out.contains("function walk("));
    }

    #[test]
    fn move_recursive_function_declaration_guards() {
        let opts = no_mangle();
        let no_reduce_funcs = MinifierOptions {
            compress: Some(CompressOptions {
                reduce_funcs: false,
                ..CompressOptions::default()
            }),
            mangle: None,
        };

        let out = minify_stable(
            "function m(ctx){function walk(x){walk=()=>0;return walk(x)}ctx.s(['walk',walk])}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(ctx){function walk(x){return(walk=()=>0)(x)}ctx.s([\"walk\",walk])}"
        );

        let out = minify_stable(
            "function m(ctx){var walk=function(x){return x?walk(x.next):x};ctx.s(['walk',walk])}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(ctx){var walk=function(x){return x&&walk(x.next)};ctx.s([\"walk\",walk])}"
        );

        let out = minify_stable(
            "function m(xs){function walk(x){return x?walk(x.next):x}for(const x of xs)walk(x)}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(xs){function walk(x){return x&&walk(x.next)}for(let x of xs)walk(x)}"
        );

        let out = minify_stable(
            "function m(){function walk(x){return x?walk(x.next):x}return function(x){return walk(x)}}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){function walk(x){return x&&walk(x.next)}return function(x){return walk(x)}}"
        );

        let out = minify_stable(
            "function m(){function walk(x){return x?walk(x.next):x}return function(){return walk(1)}()}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){function walk(x){return x&&walk(x.next)}return(()=>walk(1))()}"
        );

        let out = minify_stable(
            "function m(c,a,b){function walk(x){return x?walk(x.next):x}return c?walk(a):walk(b)}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(c,a,b){function walk(x){return x&&walk(x.next)}return c?walk(a):walk(b)}"
        );

        let out = minify_stable(
            "function outer(f){function g(){return f}return function m(ctx){function f(x){return x?f(x.next)+g():0}ctx.s(['f',f])}}",
            &opts,
        );
        assert_eq!(
            out,
            "function outer(f){function g(){return f}return function(ctx){ctx.s([\"f\",function f(x){return x?f(x.next)+g():0}])}}"
        );

        let out = minify_stable(
            "function m(ctx){function walk(x){return x?walk(x.next):x}ctx.s(['walk',walk])}",
            &no_reduce_funcs,
        );
        assert_eq!(
            out,
            "function m(ctx){function walk(x){return x&&walk(x.next)}ctx.s([\"walk\",walk])}"
        );
    }
}
