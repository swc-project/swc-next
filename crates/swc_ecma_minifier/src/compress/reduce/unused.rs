//! Unused declaration, write-only assignment, and dropped-effect analysis (`unused`).
//!
//! Eliminates unreferenced declarations and write-only assignments while
//! preserving observable initializer and right-hand-side effects. Groups of
//! declarations that only reference each other go away together; see
//! `groups`.
//!
//! ```js
//! // Before
//! function f(sideEffect) {
//!   let unused = sideEffect();
//!   unused = 1;
//!   return 0;
//! }
//!
//! // After
//! function f(sideEffect) {
//!   sideEffect();
//!   return 0;
//! }
//! ```

use std::cell::Cell;

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    ArgumentData, Ast, CallExpression, Class, ClassElementData, Expr, ExprData, Function,
    IdentifierReference, JsxIdentifier, NodeId, NodeKind, ObjectPropertyKindData,
    PrivateIdentifier, PropertyKeyData, PropertyKind, ScopeId, Stmt, SymbolId, VariableDeclarator,
    VariableKind, Visit, VisitWith,
};
use swc_next_ecma_semantic::{
    Declaration, ReferenceId, Semantic, SymbolFlags,
    scope::{ScopeFlags, ScopeKind},
};

use super::{
    Context, Declarations, Declarator, Reduction, References,
    declarations::{
        DECL_INDEX_MASK, DECL_TAG_CLASS, DECL_TAG_DECLARATOR, DECL_TAG_FUNC_DECLARATOR,
        DECL_TAG_FUNCTION, DECL_TAG_MASK, DECL_TAG_MAYBE_FUNC_DECLARATOR, Write,
    },
    in_nested_code,
    pure_calls::reads_object_literal,
};
use crate::{
    CompressOptions,
    compress::{
        builtins::{creates_empty_collection, is_object_literal, listed_object},
        effects::{
            class_members, class_part_runs_code, computed_keys, may_have_side_effects,
            may_have_side_effects_with, may_have_side_effects_with_calls, may_run_code_with_calls,
            pure_arguments,
        },
        order::Extent,
        parameters_end,
        value::skip_parentheses,
    },
    id_set::IdSet,
    mangle_private::has_private_member,
};

/// The code that removing an unused declaration removes.
#[derive(Clone, Copy)]
pub(super) enum Container {
    Function(Function),
    Declarator(VariableDeclarator),
    /// A class declaration whose members run no code other than their
    /// computed keys. Its heritage and the side effects of its computed keys
    /// are kept, so only the rest of its body is removed; see
    /// `effects::class_members`.
    Class(Class),
    /// A declarator whose initializer can have side effects. The traversal
    /// keeps the side effects, so only the reads in the parts that
    /// `Compressor::drop_value` removes are removed; see `dropped_parts`.
    Effects(VariableDeclarator),
}

/// Per-symbol state for lazy unused-declaration analysis.
#[derive(Clone, Copy, Default)]
pub(super) enum UnusedState {
    /// Not a trackable removable declaration, or already removed.
    #[default]
    None,
    /// Has at least one live use outside `extent` (and not a dropped write).
    /// `outside == 0` means the exact outside use count has not been computed
    /// yet; otherwise `outside` is the exact remaining count.
    Lazy { extent: Extent, outside: u32 },
    /// Has zero live uses outside its declaration extent (and not dropped
    /// writes), or only uses in other declarations that `queue_unused_groups`
    /// queued with it, waiting for its container to be evaluated.
    Pending,
    /// Materialized as `Container::Effects(declarator)` (whose extent is
    /// empty), still waiting for `outside` live uses to be removed.
    EffectsPending {
        declarator: VariableDeclarator,
        outside: u32,
    },
    /// Materialized as `Container::Effects(declarator)` with zero remaining
    /// live uses, queued to be removed.
    EffectsReady(VariableDeclarator),
}

/// Sentinel extent for declarations known to contain no identifier references.
/// `NO_REFS_EXTENT.contains(x)` is always `false` (even for `Extent::default()`)
/// and `extent.end == 0` identifies it in one comparison.
pub(super) const NO_REFS_EXTENT: Extent = Extent {
    start: u32::MAX,
    end: 0,
};

/// Classification of a symbol that `unused` can remove.
pub(super) enum RemovableKind {
    /// A function or class declaration that can be removed, with the maximum
    /// extent whose references its removal drops.
    Trackable { extent: Extent },
    /// A variable declaration statement that can be removed or extracted.
    TrackableVar {
        declaration: Declaration,
        declarator: Declarator,
    },
    /// A loop-head variable declarator: counted in `Reduction::removable`,
    /// but never removed or extracted by `remove_unused`.
    LoopHead,
}

impl Reduction {
    /// Removes declarations without uses, and declarations whose uses are
    /// all in removed code, in the declaration itself, or in other
    /// declarations removed with it, iterated to a fixed point. Each
    /// reference in removed code is visited once.
    pub(super) fn remove_unused(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let semantic = context.semantic;
        let order = context.order;
        let trackable = std::mem::take(&mut self.trackable);
        let initialized_now = !trackable.is_empty();
        if initialized_now {
            let len = trackable.last().map_or(0, |(symbol, _)| symbol.index() + 1);
            self.unused_states = vec![UnusedState::None; len];
            let no_removed = self.removed_count == 0;
            let has_write_only = !self.write_only.is_known_empty();
            if no_removed {
                for (symbol, extent) in trackable {
                    let uses = semantic.uses(symbol);
                    if uses.is_empty() {
                        self.unused_states[symbol.index()] = UnusedState::Pending;
                        self.pending.push(symbol);
                        continue;
                    }
                    let write_only = has_write_only && self.write_only.contains(symbol);
                    let has_outside = if !write_only {
                        extent.end == 0
                            || uses.iter().any(|&id| {
                                !extent.contains(order.extent(semantic.reference(id).node))
                            })
                    } else if extent.end == 0 {
                        uses.iter()
                            .any(|&id| !self.writes.contains_key(&semantic.reference(id).node))
                    } else {
                        uses.iter().any(|&id| {
                            let node = semantic.reference(id).node;
                            !extent.contains(order.extent(node)) && !self.writes.contains_key(&node)
                        })
                    };
                    if has_outside {
                        self.unused_states[symbol.index()] =
                            UnusedState::Lazy { extent, outside: 0 };
                    } else {
                        self.unused_states[symbol.index()] = UnusedState::Pending;
                        self.pending.push(symbol);
                    }
                }
            } else {
                for (symbol, extent) in trackable {
                    let uses = semantic.uses(symbol);
                    if uses.is_empty() {
                        self.unused_states[symbol.index()] = UnusedState::Pending;
                        self.pending.push(symbol);
                        continue;
                    }
                    let write_only = has_write_only && self.write_only.contains(symbol);
                    let has_outside = uses.iter().any(|&id| {
                        if self.is_removed(id) {
                            return false;
                        }
                        let node = semantic.reference(id).node;
                        (extent.end == 0 || !extent.contains(order.extent(node)))
                            && !(write_only && self.writes.contains_key(&node))
                    });
                    if has_outside {
                        self.unused_states[symbol.index()] =
                            UnusedState::Lazy { extent, outside: 0 };
                    } else {
                        self.unused_states[symbol.index()] = UnusedState::Pending;
                        self.pending.push(symbol);
                    }
                }
            }
        }

        let pending_key = (
            self.inlined.len(),
            self.dead_revision,
            self.moved.candidates_len(),
        );
        let recheck_pending = initialized_now || self.pending_checked != Some(pending_key);
        let (mut worklist, mut next_pending) = if recheck_pending {
            let mut worklist = std::mem::take(&mut self.pending);
            worklist.append(&mut self.ready);
            (worklist, Vec::new())
        } else {
            if self.ready.is_empty() && !self.groups_stale(ast, context, declarations, pending_key)
            {
                return;
            }
            let worklist = std::mem::take(&mut self.ready);
            let next_pending = std::mem::take(&mut self.pending);
            (worklist, next_pending)
        };
        loop {
            self.remove_queued(ast, context, declarations, &mut worklist, &mut next_pending);
            if !self.queue_unused_groups(ast, context, declarations, pending_key, &mut worklist) {
                break;
            }
        }
        self.pending = next_pending;
        self.pending_checked = Some(pending_key);
    }

    /// Removes the declarations in `worklist`, and the declarations whose
    /// last uses they remove. Declarations whose containers are not ready
    /// go to `next_pending`.
    fn remove_queued(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        worklist: &mut Vec<SymbolId>,
        next_pending: &mut Vec<SymbolId>,
    ) {
        let semantic = context.semantic;
        while let Some(symbol) = worklist.pop() {
            let container = match self.unused_states[symbol.index()] {
                UnusedState::None | UnusedState::Lazy { .. } => {
                    continue;
                }
                UnusedState::EffectsReady(declarator) => {
                    (!self.dead.contains(declarator.node_id()))
                        .then_some(Container::Effects(declarator))
                }
                // A declarator that waits for its uses in the dropped parts
                // of its initializer can go away whole after a reduction
                // removes the side effects of the initializer.
                UnusedState::Pending | UnusedState::EffectsPending { .. } => {
                    let Some((container, _)) = self
                        .container(ast, context, declarations, symbol)
                        .or_else(|| self.effects_container(ast, context, declarations, symbol))
                    else {
                        next_pending.push(symbol);
                        continue;
                    };
                    if let Container::Effects(declarator) = container {
                        let write_only = self.write_only.contains(symbol);
                        let live = self
                            .live_uses(semantic, symbol)
                            .filter(|&id| {
                                !(write_only
                                    && self.writes.contains_key(&semantic.reference(id).node))
                            })
                            .count();
                        if live > 0 {
                            next_pending.push(symbol);
                            self.unused_states[symbol.index()] = UnusedState::EffectsPending {
                                declarator,
                                outside: live as u32,
                            };
                            continue;
                        }
                    }
                    // No live use counts as a use inside a declarator in skipped
                    // code.
                    match container {
                        Container::Declarator(declarator)
                            if self.dead.contains(declarator.node_id()) =>
                        {
                            None
                        }
                        container => Some(container),
                    }
                }
            };
            self.unused_states[symbol.index()] = UnusedState::None;
            if !self.removed_symbols.insert(symbol) {
                continue;
            }
            if let Some(container) = container {
                self.remove_references(ast, context, container, worklist);
            }
            if self.write_only.contains(symbol) {
                self.drop_writes(ast, context, symbol, worklist);
            }
        }
    }

    /// Collects the removable bindings that `write_only` holds: `var` and
    /// `let` bindings declared by a declaration statement and written by
    /// plain writes whose values are unused. Like SWC v1, the minifier
    /// assumes that no temporal dead zone violation occurs, so a removed write
    /// to a `let` binding, as in `f(() => { a = 1 }); let a`, does not keep
    /// the error that the write could throw. A write whose value is used, as
    /// in `return a = b` or `(a = b).c`, keeps its binding: `collapse_vars`
    /// moves writes into such positions, and a repeated pass would remove the
    /// bindings that it leaves. Removing a write changes which value an
    /// anonymous function or class takes its name from, so `keep_fn_names`
    /// and `keep_class_names` keep the writes.
    pub(super) fn collect_write_only(
        &mut self,
        context: &Context<'_, '_>,
        write_only_candidates: &IdSet<SymbolId>,
        writes: &[(NodeId, Write)],
    ) {
        if write_only_candidates.is_known_empty() {
            return;
        }
        let semantic = context.semantic;
        let mut used_writes = IdSet::default();
        for &(node, write) in writes {
            let Some(id) = semantic.reference_of(node) else {
                continue;
            };
            let Some(symbol) = semantic.reference(id).symbol else {
                continue;
            };
            if !write_only_candidates.contains(symbol) {
                continue;
            }
            if write.unused {
                if !used_writes.contains(symbol) {
                    self.write_only.insert(symbol);
                    self.writes.insert(node, write);
                }
            } else {
                used_writes.insert(symbol);
            }
        }
        for symbol in used_writes.iter() {
            self.write_only.remove(symbol);
        }
    }

    /// Records the reads of the lexical bindings of functions and classes
    /// that the group search starts from, after their initialization and
    /// outside nested functions, as reads that cannot throw. A table that holds
    /// such a function or class, as in `const f = () => g(); const t = { f }`,
    /// can then go away with its group.
    pub(super) fn collect_initialized_function_reads(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let semantic = context.semantic;
        for &(symbol, _, searched) in &self.group_members {
            if !searched || context.not_read_only.contains(symbol) {
                continue;
            }
            let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
            let initialized = if declaration.flags.contains(SymbolFlags::CLASS) {
                // A class declaration binds its name after its body, unless a
                // switch jumps past it.
                match declarations.class(symbol, declaration.node) {
                    Some(class)
                        if ast.node_kind(semantic.scope(declaration.scope).node)
                            != NodeKind::SwitchStatement =>
                    {
                        context.order.extent(class.node_id()).end
                    }
                    _ => continue,
                }
            } else if declaration.flags.contains(SymbolFlags::BLOCK_SCOPED_VAR)
                && ast.node_kind(semantic.scope(declaration.scope).node)
                    != NodeKind::SwitchStatement
                && let Some(declarator) = declarations.statement(symbol, declaration.node)
            {
                // The group search starts from declarators of functions and
                // classes only.
                declarator.extent.end
            } else {
                continue;
            };
            for &id in semantic.uses(symbol) {
                let reference = semantic.reference(id);
                if context.order.start(reference.node) >= initialized
                    && !in_nested_function(semantic, reference.scope, declaration.scope)
                {
                    self.initialized_function_reads.insert(reference.node);
                }
            }
        }
    }

    /// A fresh function can receive ordinary data properties when the built-in
    /// prototypes are pristine. Ignore these writes in the live use count, so
    /// removing an unused annotated call can also remove its function argument.
    pub(super) fn collect_property_writes(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let semantic = context.semantic;
        let mut candidates = IdSet::default();
        let mut by_receiver = FxHashMap::default();
        for &(node, assignment) in &declarations.property_writes {
            if let Some(id) = semantic.reference_of(node) {
                let mut matched = false;
                if let Some(symbol) = semantic.reference(id).symbol
                    && self.removable.contains(symbol)
                {
                    candidates.insert(symbol);
                    matched = true;
                }
                if matched {
                    by_receiver.insert(node, assignment);
                }
            }
        }
        for symbol in candidates.iter() {
            let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
            let Some(initialized) = declarations.function_init_end(ast, semantic, declaration)
            else {
                continue;
            };
            if context.not_read_only.contains(symbol) {
                continue;
            }
            for &id in semantic.uses(symbol) {
                let reference = semantic.reference(id);
                if context.order.start(reference.node) < initialized
                    || in_nested_code(semantic, reference.scope, declaration.scope)
                {
                    continue;
                }
                if declaration.flags.contains(SymbolFlags::BLOCK_SCOPED_VAR) {
                    self.initialized_function_reads.insert(reference.node);
                }
                if let Some(&assignment) = by_receiver.get(&reference.node) {
                    self.write_only.insert(symbol);
                    self.writes.insert(
                        reference.node,
                        Write {
                            assignment,
                            unused: true,
                        },
                    );
                }
            }
        }
    }

    /// Whether `node` reads a local binding that is initialized whenever it
    /// can run: a lexical function or class checked by
    /// `collect_initialized_function_reads` or `collect_property_writes`, a
    /// `var` binding, a function declaration, or a parameter or a
    /// `catch` binding read after the parameter list or the binding pattern.
    pub(super) fn pure_local_read(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        node: NodeId,
    ) -> bool {
        if self.initialized_function_reads.contains(node) {
            return true;
        }
        let semantic = context.semantic;
        if ast.node_kind(node) != NodeKind::IdentifierReference {
            return false;
        }
        let Some(id) = semantic.reference_of(node) else {
            return false;
        };
        let reference = semantic.reference(id);
        let Some(symbol) = reference.symbol else {
            return false;
        };
        let flags = semantic.symbol_flags(symbol);
        reference.flags.is_read_only()
        && context.in_function.contains(symbol)
        && flags.intersects(
            SymbolFlags::FUNCTION_SCOPED_VAR
                | SymbolFlags::PARAMETER
                | SymbolFlags::FUNCTION
                | SymbolFlags::CATCH_VAR,
        )
        && !flags.contains(SymbolFlags::FUNCTION_EXPRESSION)
        // A parameter is uninitialized while the parameter list runs, as in
        // `function (a = (b = c, 1), c) {}`, and so is a `catch` binding
        // while its pattern runs.
        && (!flags.intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
            || semantic.declarations(symbol).all(|declaration| {
                !declaration
                    .flags
                    .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
                    || parameters_end(ast, semantic, context.order, declaration.scope)
                        .is_some_and(|end| end == 0 || context.order.start(node) >= end)
            }))
    }

    /// Records the writes of the removed `symbol` in `dropped_writes`, and
    /// removes the reads that the traversal drops with the values of the
    /// live writes: all reads in a value without side effects, and the reads
    /// in the dropped parts of other values; see `dropped_parts`.
    pub(super) fn drop_writes(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        symbol: SymbolId,
        worklist: &mut Vec<SymbolId>,
    ) {
        let semantic = context.semantic;
        for &id in semantic.uses(symbol) {
            let node = semantic.reference(id).node;
            let Some(&write) = self.writes.get(&node) else {
                continue;
            };
            self.dropped_writes.insert(write.assignment.node_id());
            let value = write.assignment.right(ast);
            if self.is_removed(id) || !context.options.side_effects {
                continue;
            }
            // The traversal drops the local reads in the value, but inspects
            // the members of a class in it without them; see
            // `Compressor::collect_effects`.
            let scope = semantic.reference(id).scope;
            let replaced = |node: NodeId| {
                context.globals_filter.contains(node)
                    || self.inlined_set.contains(node)
                    || self.pure_local_read(ast, context, node)
                        && semantic.reference_of(node).is_some_and(|read| {
                            !in_nested_code(semantic, semantic.reference(read).scope, scope)
                        })
            };
            let mut finder = References {
                ast,
                semantic,
                found: Vec::new(),
            };
            if may_have_side_effects_with(ast, value, &replaced) {
                // The traversal keeps only the side effects of the value.
                let mut reads = Vec::new();
                let pure = |node| {
                    self.pure_local_read(ast, context, node)
                        && !context.globals_filter.contains(node)
                };
                dropped_parts(ast, value, context.options, &mut finder, &pure, &mut reads);
                for read in reads {
                    self.dropped_reads.insert(read);
                }
                for id in finder.found {
                    self.remove_reference(context, id, worklist);
                }
                continue;
            }
            value.visit_with(&mut finder);
            for id in finder.found {
                self.dropped_reads.insert(semantic.reference(id).node);
                self.remove_reference(context, id, worklist);
            }
        }
    }

    /// Marks the references in `container` as removed code, and queues the
    /// containers that lose their last use outside removed code and
    /// themselves. The references are found in the nodes, so a live read
    /// elsewhere that shares a source span, as a clone from a transform
    /// does, stays a use.
    pub(super) fn remove_references(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        container: Container,
        worklist: &mut Vec<SymbolId>,
    ) {
        let mut finder = References {
            ast,
            semantic: context.semantic,
            found: Vec::new(),
        };
        match container {
            Container::Function(function) => function.visit_with(&mut finder),
            Container::Declarator(declarator) => {
                declarator.visit_with(&mut finder);
                // The traversal drops a removed declarator whole, or keeps
                // the side effects of its initializer without the reads of
                // local bindings that cannot throw; see `container`.
                for &id in &finder.found {
                    let node = context.semantic.reference(id).node;
                    if self.pure_local_read(ast, context, node) {
                        self.dropped_reads.insert(node);
                    }
                }
            }
            Container::Class(class) => {
                members_without_keys(ast, class, &mut finder);
                if context.options.side_effects {
                    // The traversal keeps the side effects of the computed
                    // keys, without the reads of local bindings; see
                    // `Compressor::extract_class`.
                    let mut reads = Vec::new();
                    let pure = |node| self.pure_local_read(ast, context, node);
                    for key in computed_keys(ast, class) {
                        dropped_parts(ast, key, context.options, &mut finder, &pure, &mut reads);
                    }
                    for read in reads {
                        self.dropped_reads.insert(read);
                    }
                } else {
                    // The traversal drops the keys without side effects.
                    for key in computed_keys(ast, class) {
                        if !may_have_side_effects(ast, key) {
                            key.visit_with(&mut finder);
                        }
                    }
                }
            }
            Container::Effects(declarator) => {
                if let Some(init) = declarator.init(ast) {
                    // The traversal keeps the side effects of the
                    // initializer, without the reads of local bindings.
                    let mut reads = Vec::new();
                    let pure = |node| self.pure_local_read(ast, context, node);
                    let init = unused_listed_object(ast, context, init)
                        .filter(|&object| is_object_literal(ast, object))
                        .unwrap_or(init);
                    dropped_parts(ast, init, context.options, &mut finder, &pure, &mut reads);
                    for read in reads {
                        self.dropped_reads.insert(read);
                    }
                }
            }
        }
        for id in finder.found {
            self.remove_reference(context, id, worklist);
        }
    }

    /// The container of an unused declarator whose initializer can have
    /// side effects and cannot become constant, which the traversal replaces
    /// with the side effects. A declarator in skipped code is removed whole;
    /// see `container`.
    pub(super) fn effects_container(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
    ) -> Option<(Container, bool)> {
        let options = context.options;
        if !options.side_effects {
            return None;
        }
        let semantic = context.semantic;
        if semantic
            .symbol_flags(symbol)
            .intersects(SymbolFlags::FUNCTION | SymbolFlags::CLASS)
        {
            return None;
        }
        let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
        let declarator = declarations.statement(symbol, declaration.node)?;
        let init = declarator.init?;
        // The traversal keeps an initializer that takes its name from the
        // binding, see `Compressor::extractable`, and keeps the whole
        // initializer without `side_effects`.
        (!self.dead.contains(declarator.node.node_id())
            && !self.may_become_constant(ast, context, init)
            && !crate::mangle::takes_name(
                ast,
                init,
                options.keep_fn_names,
                options.keep_class_names,
            ))
        .then_some((Container::Effects(declarator.node), false))
    }

    /// Marks the reference `id` as removed code, and queues its target
    /// when it loses its last use outside removed code and its declaration.
    pub(super) fn remove_reference(
        &mut self,
        context: &Context<'_, '_>,
        id: ReferenceId,
        worklist: &mut Vec<SymbolId>,
    ) {
        let semantic = context.semantic;
        if !self.removed_references.insert(id) {
            return;
        }
        self.removed_count += 1;
        let reference = semantic.reference(id);
        if self.live_uses.is_empty() {
            self.live_uses = semantic
                .symbol_ids()
                .map(|id| semantic.uses(id).len() as u32)
                .collect();
        }
        if let Some(symbol) = reference.symbol {
            self.live_uses[symbol.index()] -= 1;
            if let Some(lost) = &mut self.lost_uses {
                lost.insert(symbol);
            }
            if !reference.flags.is_read_only() && self.dormant_written.is_some() {
                self.maybe_queue_written_promotion(semantic, symbol);
            }
        }
        let Some(target) = reference.symbol else {
            return;
        };
        let Some(&state) = self.unused_states.get(target.index()) else {
            return;
        };
        match state {
            UnusedState::None | UnusedState::Pending | UnusedState::EffectsReady(_) => {}
            UnusedState::Lazy { extent, outside } => {
                let node = reference.node;
                let write_only = self.write_only.contains(target);
                if (extent.end != 0 && extent.contains(context.order.extent(node)))
                    || write_only && self.writes.contains_key(&node)
                {
                    return;
                }
                self.groups_lost.push(target);
                // The count is taken when a use is first removed, after this one.
                let remaining = if outside == 0 {
                    let live = self.live_uses[target.index()];
                    if live == 0 || (extent.end == 0 && !write_only) {
                        live
                    } else {
                        semantic
                            .uses(target)
                            .iter()
                            .filter(|&&use_id| {
                                !self.removed_references.contains(use_id) && {
                                    let node = semantic.reference(use_id).node;
                                    (extent.end == 0
                                        || !extent.contains(context.order.extent(node)))
                                        && !(write_only && self.writes.contains_key(&node))
                                }
                            })
                            .count() as u32
                    }
                } else {
                    outside - 1
                };
                if remaining == 0 {
                    self.unused_states[target.index()] = UnusedState::Pending;
                    worklist.push(target);
                } else {
                    self.unused_states[target.index()] = UnusedState::Lazy {
                        extent,
                        outside: remaining,
                    };
                }
            }
            UnusedState::EffectsPending {
                declarator,
                outside,
            } => {
                if self.write_only.contains(target) && self.writes.contains_key(&reference.node) {
                    return;
                }
                let remaining = outside - 1;
                if remaining == 0 {
                    self.unused_states[target.index()] = UnusedState::EffectsReady(declarator);
                    worklist.push(target);
                } else {
                    self.unused_states[target.index()] = UnusedState::EffectsPending {
                        declarator,
                        outside: remaining,
                    };
                }
            }
        }
    }

    /// The code that removing an unused declaration of `symbol` removes, and
    /// whether the traversal must remove the declarator although its
    /// initializer can have side effects: the initializer is a constant
    /// written with reads, or it is in skipped code. `None` when the
    /// traversal keeps the declaration.
    ///
    /// A local function declaration is removed, and so is a declarator of a
    /// single name in a declaration statement whose initializer has no side
    /// effects or never runs.
    pub(super) fn container(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
    ) -> Option<(Container, bool)> {
        let semantic = context.semantic;
        let flags = semantic.symbol_flags(symbol);
        let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
        if flags.contains(SymbolFlags::FUNCTION) {
            return declarations
                .function(symbol, declaration.node)
                .map(|function| (Container::Function(function), false));
        }
        // The traversal inspects the members with their replaced reads.
        let replaced =
            |node: NodeId| context.globals_filter.contains(node) || self.inlined_set.contains(node);
        // The traversal drops empty collections; see
        // `Compressor::creates_empty_collection`.
        let collection = |expr: Expr| {
            matches!(ast.expr_data(expr), ExprData::NewExpression(new)
                if creates_empty_collection(ast, new, context.collections))
        };
        if flags.contains(SymbolFlags::CLASS) {
            let class = declarations.class(symbol, declaration.node)?;
            // The traversal removes the body of a removed class whole, with
            // the side effects in code that a decided branch skips and the
            // reads of local bindings that cannot throw.
            let skipped = |node: NodeId| {
                replaced(node)
                    || self.dead.contains(node)
                    || self.pure_local_read(ast, context, node)
            };
            let effects =
                |expr: Expr| may_have_side_effects_with_calls(ast, expr, &skipped, &collection);
            return (!class_members(ast, class, &effects)
                && !keeps_class(ast, context.semantic, class))
            .then_some((Container::Class(class), false));
        }
        let declarator = declarations.statement(symbol, declaration.node)?;
        let container = Container::Declarator(declarator.node);
        // A read of a local binding that is initialized whenever it can run
        // cannot throw, so an alias such as `var a = b` is removed with its
        // read.
        let pure = |node: NodeId| replaced(node) || self.pure_local_read(ast, context, node);
        let constant = match declarator.init {
            Some(init) => {
                if self.dead.contains(declarator.node.node_id()) {
                    return Some((container, true));
                }
                // An initializer whose calls only return values has no side
                // effects, but the traversal does not know these calls; see
                // `is_pure_call`.
                let used_pure_call = Cell::new(false);
                let mut init = init;
                if let Some(object) = unused_listed_object(ast, context, init) {
                    if reads_object_literal(ast, context, declarations, object.node_id()) {
                        return Some((container, true));
                    }
                    if is_object_literal(ast, object) {
                        used_pure_call.set(true);
                        init = object;
                    }
                }
                let has_effects =
                    may_have_side_effects_with_calls(ast, init, &pure, &|expr| match ast
                        .expr_data(expr)
                    {
                        ExprData::CallExpression(call) if context.options.side_effects => {
                            let is_pure = self.is_pure_call(ast, context, declarations, call);
                            if is_pure {
                                used_pure_call.set(true);
                            }
                            is_pure
                        }
                        _ => collection(expr),
                    });
                if has_effects {
                    // The initializer of a declarator in skipped code never
                    // runs. The traversal removes the declarator before it
                    // removes the skipped code, so that `hoist_vars` does not
                    // declare the name. So it does a declarator whose side
                    // effects are all in code that a decided branch skips.
                    let skipped = |node: NodeId| pure(node) || self.dead.contains(node);
                    let runs_code = || {
                        // Without `side_effects`, the traversal keeps the
                        // annotated calls around the skipped code, as `b()` in
                        // `/* #__PURE__ */ b() && false ? a() : 1`.
                        if !context.options.side_effects {
                            return may_run_code_with_calls(ast, init, &skipped, &collection);
                        }
                        may_have_side_effects_with_calls(ast, init, &skipped, &|expr| match ast
                            .expr_data(expr)
                        {
                            ExprData::CallExpression(call) => {
                                self.is_pure_call(ast, context, declarations, call)
                            }
                            _ => collection(expr),
                        })
                    };
                    let removed = self.constant(ast, context, declarations, init).is_some()
                        || !self.dead.is_known_empty() && !runs_code();
                    return removed.then_some((container, true));
                }
                used_pure_call.get()
            }
            None => false,
        };
        Some((container, constant))
    }
}

/// Whether `scope` is in a function that is nested in `declared`. Such a
/// function can run before the code of `declared` that precedes it, but the
/// code of a class runs only after the code of `declared` reaches the class,
/// as `static b = a` in `const a = () => {}; class C { static b = a }`.
fn in_nested_function(semantic: &Semantic<'_>, scope: ScopeId, declared: ScopeId) -> bool {
    let mut ancestor = Some(scope);
    while let Some(id) = ancestor {
        if id == declared {
            return false;
        }
        let scope = semantic.scope(id);
        if scope.kind == ScopeKind::Function {
            return true;
        }
        ancestor = scope.parent;
    }
    false
}

/// Whether the class created at `node` is outside strict code.
fn in_sloppy_code(semantic: &Semantic<'_>, node: NodeId) -> bool {
    semantic
        .scope_of(node)
        .and_then(|scope| semantic.scope(scope).parent)
        .is_none_or(|parent| !semantic.scope(parent).flags.contains(ScopeFlags::STRICT))
}

/// Whether the heritage or the computed keys of `class` keep the class:
/// removing the class would move code other than reads out of strict code,
/// see `effects::class_part_runs_code`, would leave a read of the name of the
/// class, as in `class C extends f(() => C) {}` or
/// `class C { [f(() => C)]() {} }`, or would leave a key that names a
/// private name while the class has private members, as in
/// `class { [a.#b]() {} #b }`. A direct
/// `eval` can make these reads too.
pub(in crate::compress) fn keeps_class(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    class: Class,
) -> bool {
    let heritage = class.super_class(ast);
    if heritage.is_none() && computed_keys(ast, class).next().is_none() {
        return false;
    }
    if in_sloppy_code(semantic, class.node_id())
        && heritage
            .into_iter()
            .chain(computed_keys(ast, class))
            .any(|part| class_part_runs_code(ast, part))
    {
        return true;
    }
    let symbol = class
        .id(ast)
        .and_then(|binding| semantic.symbol_of(binding.node_id()));
    let mut finder = ClassReads {
        ast,
        semantic,
        symbol,
        private_names: false,
        found: false,
    };
    // The heritage cannot name the private members of the class.
    if symbol.is_some()
        && let Some(heritage) = heritage
    {
        heritage.visit_with(&mut finder);
    }
    // A key can name only the private members of enclosing classes when the
    // class has none, and these stay in scope.
    finder.private_names = has_private_member(ast, class.body(ast));
    for key in computed_keys(ast, class) {
        key.visit_with(&mut finder);
    }
    finder.found
}

/// Finds the reads in the heritage or the computed keys of a class that
/// removing the class would leave: of the name of the class, of its private
/// names with `private_names`, and of either in a direct `eval`.
struct ClassReads<'a, 'b> {
    ast: &'b Ast<'a>,
    semantic: &'b Semantic<'a>,
    symbol: Option<SymbolId>,
    private_names: bool,
    found: bool,
}

impl<'a> Visit<'a> for ClassReads<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    #[inline]
    fn visit_stmt(&mut self, node: Stmt) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_expr(&mut self, node: Expr) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_call_expression(&mut self, node: CallExpression) {
        if self.found {
            return;
        }
        if crate::dynamic::direct_eval(self.ast, node).is_some() {
            self.found = true;
            return;
        }
        node.visit_children_with(self);
    }

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        if !self.found && self.reads_symbol(node.node_id()) {
            self.found = true;
        }
    }

    #[inline]
    fn visit_jsx_identifier(&mut self, node: JsxIdentifier) {
        if !self.found && self.reads_symbol(node.node_id()) {
            self.found = true;
        }
    }

    #[inline]
    fn visit_private_identifier(&mut self, _: PrivateIdentifier) {
        if self.private_names {
            self.found = true;
        }
    }
}

impl ClassReads<'_, '_> {
    fn reads_symbol(&self, node: NodeId) -> bool {
        self.symbol.is_some()
            && self
                .semantic
                .reference_of(node)
                .is_some_and(|id| self.semantic.reference(id).symbol == self.symbol)
    }
}

/// Finds the references in the members of `class`, without the computed
/// keys, which removing the class keeps; see `effects::computed_keys`.
pub(super) fn members_without_keys<'a>(
    ast: &Ast<'a>,
    class: Class,
    finder: &mut References<'a, '_>,
) {
    for id in class.body(ast).body(ast).iter() {
        match ast.class_element_data(ast.get_node_in_sub_range(id)) {
            ClassElementData::MethodDefinition(method) => {
                method.value(ast).visit_with(finder);
            }
            ClassElementData::PropertyDefinition(property) => {
                if let Some(value) = property.value(ast) {
                    value.visit_with(finder);
                }
            }
            ClassElementData::StaticBlock(block) => block.visit_with(finder),
            ClassElementData::TsMethodDefinition(_) | ClassElementData::TsIndexSignature(_) => {}
        }
    }
}

/// The object whose keys the unused initializer `init` lists, when the
/// traversal drops the call; see `listed_object`.
fn unused_listed_object(ast: &Ast<'_>, context: &Context<'_, '_>, init: Expr) -> Option<Expr> {
    let options = context.options;
    if !options.side_effects {
        return None;
    }
    let object = listed_object(ast, init, context.namespaces)?;
    // A define replaces the function.
    (!options.defines.contains_key("Object") && !options.defines.contains_key("Object.keys"))
        .then_some(object)
}

/// Finds the references in the parts of `expr` that
/// `Compressor::collect_effects` removes from a value that is unused:
/// functions, the members of classes whose members have no side effects,
/// the callees of calls with `/* #__PURE__ */` annotations, and such parts
/// in arrays, objects, sequences, and the arguments of annotated calls. Reads and other code
/// with side effects are kept.
///
/// With `pure`, the reads that it accepts are dropped too, and are added to
/// `reads`, so the traversal removes them; see `Reduction::pure_local_read`.
pub(super) fn dropped_parts<'a>(
    ast: &Ast<'a>,
    expr: Expr,
    options: &CompressOptions,
    finder: &mut References<'a, '_>,
    pure: &dyn Fn(NodeId) -> bool,
    reads: &mut Vec<NodeId>,
) {
    match ast.expr_data(expr) {
        ExprData::IdentifierReference(_) if pure(expr.node_id()) => {
            if let Some(id) = finder.semantic.reference_of(expr.node_id()) {
                finder.found.push(id);
                reads.push(expr.node_id());
            }
        }
        ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => expr.visit_with(finder),
        ExprData::Class(class)
            if !class_members(ast, class, &|expr| may_have_side_effects(ast, expr))
                && !keeps_class(ast, finder.semantic, class) =>
        {
            members_without_keys(ast, class, finder);
            for part in class
                .super_class(ast)
                .into_iter()
                .chain(computed_keys(ast, class))
            {
                dropped_parts(ast, part, options, finder, pure, reads);
            }
        }
        ExprData::ParenthesizedExpression(parenthesized) => {
            dropped_parts(
                ast,
                parenthesized.expression(ast),
                options,
                finder,
                pure,
                reads,
            );
        }
        ExprData::SequenceExpression(sequence) => {
            for id in sequence.expressions(ast).iter() {
                dropped_parts(
                    ast,
                    ast.get_node_in_sub_range(id),
                    options,
                    finder,
                    pure,
                    reads,
                );
            }
        }
        ExprData::CallExpression(_) | ExprData::NewExpression(_) => {
            let Some(arguments) = pure_arguments(ast, expr) else {
                return;
            };
            let callee = match ast.expr_data(expr) {
                ExprData::CallExpression(call) => call.callee(ast),
                ExprData::NewExpression(new) => new.callee(ast),
                _ => unreachable!(),
            };
            callee.visit_with(finder);
            for id in arguments.iter() {
                let ArgumentData::Expr(argument) = ast.argument_data(ast.get_node_in_sub_range(id))
                else {
                    unreachable!();
                };
                dropped_parts(ast, argument, options, finder, pure, reads);
            }
        }
        ExprData::ArrayExpression(array) => {
            let elements: Vec<_> = array
                .elements(ast)
                .iter()
                .filter_map(|id| ast.get_node_in_sub_range(id))
                .collect();
            if elements
                .iter()
                .all(|element| matches!(ast.argument_data(*element), ArgumentData::Expr(_)))
            {
                for element in elements {
                    if let ArgumentData::Expr(element) = ast.argument_data(element) {
                        dropped_parts(ast, element, options, finder, pure, reads);
                    }
                }
            }
        }
        ExprData::ObjectExpression(object) => {
            let mut parts = Vec::new();
            for id in object.properties(ast).iter() {
                let ObjectPropertyKindData::ObjectProperty(property) =
                    ast.object_property_kind_data(ast.get_node_in_sub_range(id))
                else {
                    return;
                };
                if let PropertyKeyData::Expr(key) = ast.property_key_data(property.key(ast)) {
                    parts.push(key);
                }
                let value = property.value(ast);
                // `side_effects::collect_effects` keeps the whole object literal
                // when `keep_class_names` preserves a named anonymous class
                // property with side effects or heritage.
                if options.keep_class_names
                    && !property.method(ast)
                    && property.kind(ast) == PropertyKind::Init
                    && crate::mangle::takes_name(ast, value, false, true)
                    && let ExprData::Class(class) = ast.expr_data(skip_parentheses(ast, value))
                    && (class_members(ast, class, &|expr| may_have_side_effects(ast, expr))
                        || keeps_class(ast, finder.semantic, class))
                {
                    return;
                }
                parts.push(value);
            }
            for part in parts {
                dropped_parts(ast, part, options, finder, pure, reads);
            }
        }
        _ => {}
    }
}

/// Classifies `symbol` (known to be in `context.in_function` with non-empty
/// `symbol_decls` entry `raw`) if it is a local function declaration, class
/// declaration, or variable declared once with a single name.
#[inline]
pub(super) fn removable_kind(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    declarations: &Declarations,
    symbol: SymbolId,
    raw: u32,
) -> Option<RemovableKind> {
    let semantic = context.semantic;
    let flags = semantic.symbol_flags(symbol);
    if flags.intersects(
        SymbolFlags::PARAMETER
            | SymbolFlags::CATCH_VAR
            | SymbolFlags::FUNCTION_EXPRESSION
            | SymbolFlags::CLASS_EXPRESSION
            | SymbolFlags::ANY_IMPORT,
    ) || !flags.intersects(
        SymbolFlags::FUNCTION
            | SymbolFlags::CLASS
            | SymbolFlags::FUNCTION_SCOPED_VAR
            | SymbolFlags::BLOCK_SCOPED_VAR,
    ) {
        return None;
    }
    if semantic.declaration_ids(symbol).len() != 1 {
        return None;
    }
    let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
    match raw & DECL_TAG_MASK {
        DECL_TAG_DECLARATOR | DECL_TAG_FUNC_DECLARATOR | DECL_TAG_MAYBE_FUNC_DECLARATOR => {
            if flags.intersects(SymbolFlags::FUNCTION | SymbolFlags::CLASS) {
                return None;
            }
            let (_, binding, declarator) =
                declarations.declarator_list[(raw & DECL_INDEX_MASK) as usize];
            if binding != declaration.node {
                return None;
            }
            let removable = match declarator.kind {
                VariableKind::Var => true,
                VariableKind::Let | VariableKind::Const => {
                    !declarations.blocks_function(ast, semantic.symbol_name(symbol))
                }
                _ => false,
            };
            if !removable {
                return None;
            }
            if declarator.in_loop_head {
                Some(RemovableKind::LoopHead)
            } else {
                Some(RemovableKind::TrackableVar {
                    declaration,
                    declarator,
                })
            }
        }
        DECL_TAG_FUNCTION => {
            if !flags.contains(SymbolFlags::FUNCTION) {
                return None;
            }
            let scope = semantic.scope(declaration.scope);
            // A function in a block can also bind a name in the function scope.
            // The name of a function that is the body of an `if` is declared in
            // the function's own scope.
            if !matches!(
                scope.kind,
                ScopeKind::Function
                    | ScopeKind::FunctionBody
                    | ScopeKind::Global
                    | ScopeKind::Module
            ) {
                return None;
            }
            let (binding, function, _) =
                declarations.function_list[(raw & DECL_INDEX_MASK) as usize];
            let function = (binding == declaration.node)
                .then_some(function)
                .flatten()?;
            (scope.node != function.node_id()).then(|| RemovableKind::Trackable {
                extent: context.order.extent(function.node_id()),
            })
        }
        DECL_TAG_CLASS => {
            if !flags.contains(SymbolFlags::CLASS) {
                return None;
            }
            let (binding, class) = declarations.class_list[(raw & DECL_INDEX_MASK) as usize];
            if binding != declaration.node {
                return None;
            }
            let symbol_name = semantic.symbol_name(symbol);
            (!declarations.blocks_function(ast, symbol_name)).then(|| RemovableKind::Trackable {
                extent: context.order.extent(class.body(ast).node_id()),
            })
        }
        _ => removable_kind_overflow(
            ast,
            context,
            declarations,
            symbol,
            semantic.symbol_name(symbol),
            flags,
            declaration,
        ),
    }
}

#[cold]
#[inline(never)]
fn removable_kind_overflow(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    declarations: &Declarations,
    symbol: SymbolId,
    name: swc_next_ecma_ast::AstWtf8,
    flags: SymbolFlags,
    declaration: Declaration,
) -> Option<RemovableKind> {
    if flags.contains(SymbolFlags::FUNCTION) {
        let scope = context.semantic.scope(declaration.scope);
        if !matches!(
            scope.kind,
            ScopeKind::Function | ScopeKind::FunctionBody | ScopeKind::Global | ScopeKind::Module
        ) {
            return None;
        }
        let function = declarations.function(symbol, declaration.node)?;
        return (scope.node != function.node_id()).then(|| RemovableKind::Trackable {
            extent: context.order.extent(function.node_id()),
        });
    }
    if flags.contains(SymbolFlags::CLASS) {
        let class = declarations.class(symbol, declaration.node)?;
        return (!declarations.blocks_function(ast, name)).then(|| RemovableKind::Trackable {
            extent: context.order.extent(class.body(ast).node_id()),
        });
    }
    let declarator = declarations.declarator(symbol, declaration.node)?;
    let removable = match declarator.kind {
        VariableKind::Var => true,
        VariableKind::Let | VariableKind::Const => !declarations.blocks_function(ast, name),
        _ => false,
    };
    if !removable {
        return None;
    }
    if declarator.in_loop_head {
        Some(RemovableKind::LoopHead)
    } else {
        Some(RemovableKind::TrackableVar {
            declaration,
            declarator,
        })
    }
}
