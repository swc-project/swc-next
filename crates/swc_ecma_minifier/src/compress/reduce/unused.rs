//! Unused declaration, write-only assignment, and dropped-effect analysis (`unused`).
//!
//! Eliminates unreferenced declarations, functions that only reference each
//! other, and write-only assignments while preserving observable initializer
//! and right-hand-side effects.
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
    ArgumentData, Ast, CallExpression, Class, Expr, ExprData, Function, IdentifierReference,
    JsxIdentifier, NodeId, NodeKind, ObjectPropertyKindData, PropertyKeyData, PropertyKind, Stmt,
    SymbolId, VariableDeclarator, VariableKind, Visit, VisitWith,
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
};
use crate::{
    CompressOptions,
    compress::{
        effects::{
            class_members, heritage_runs_code, may_have_side_effects, may_have_side_effects_with,
            may_have_side_effects_with_calls, pure_arguments,
        },
        order::Extent,
        parameters_end,
        value::{Value, skip_parentheses},
    },
    id_set::IdSet,
};

/// The code that removing an unused declaration removes.
#[derive(Clone, Copy)]
pub(super) enum Container {
    Function(Function),
    Declarator(VariableDeclarator),
    /// A class declaration whose members have no side effects. Its
    /// heritage is kept, so only its body is removed; see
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
    /// writes), waiting for its container to be evaluated.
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
                UnusedState::None
                | UnusedState::Lazy { .. }
                | UnusedState::EffectsPending { .. } => {
                    continue;
                }
                UnusedState::EffectsReady(declarator) => {
                    (!self.dead.contains(declarator.node_id()))
                        .then_some(Container::Effects(declarator))
                }
                UnusedState::Pending => {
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

    /// Marks as pending the declarations that are used only in each other,
    /// as functions that only call each other, and queues them in
    /// `worklist`. Returns whether it queued any.
    ///
    /// A use outside the extent of a declaration is covered by the innermost
    /// extent of another declaration that holds it. A declaration stays when
    /// one of its uses is not covered, or is covered by a declaration that
    /// stays. A declaration is declared inside the declarations whose extents
    /// hold it, so its uses are inside them too, and the innermost extent is
    /// enough.
    ///
    /// The search starts from functions and classes. A variable that the
    /// traversal removes whole joins it when its initializer holds a use that
    /// no declaration in the search covers, as in `const table = { check }`,
    /// so that the groups that such variables connect go away together.
    fn queue_unused_groups(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        pending_key: (usize, u32, usize),
        worklist: &mut Vec<SymbolId>,
    ) -> bool {
        if !self.groups_stale(ast, context, declarations, pending_key) {
            return false;
        }
        self.groups_checked = Some(pending_key);
        self.groups_lost_use = false;
        self.groups_blocked.clear();
        let semantic = context.semantic;
        let order = context.order;
        let lazy = |symbol: SymbolId| {
            matches!(self.unused_states[symbol.index()], UnusedState::Lazy { .. })
        };
        // The declarations that the search starts from, then the variables.
        let mut members: Vec<(SymbolId, Extent)> = self
            .group_members
            .iter()
            .filter(|&&(symbol, _, searched)| searched && lazy(symbol))
            .map(|&(symbol, extent, _)| (symbol, extent))
            .collect();
        let searched = members.len();
        if searched == 0 {
            return false;
        }
        members.extend(
            self.group_members
                .iter()
                .filter(|&&(symbol, _, searched)| !searched && lazy(symbol))
                .map(|&(symbol, extent, _)| (symbol, extent)),
        );
        let searched_covers = Covers::new(&members[..searched], 0);
        let variable_covers = Covers::new(&members[searched..], searched as u32);
        // The traversal keeps a declaration without a container, so its
        // extent covers no use.
        let mut blocked = vec![false; members.len()];
        loop {
            // Whether each member is in the search.
            let mut active = vec![false; members.len()];
            active[..searched].fill(true);
            let mut scan: Vec<u32> = (0..searched as u32)
                .filter(|&member| !blocked[member as usize])
                .collect();
            // Whether the uses of each member were scanned or are queued. A
            // variable is scanned only when it covers a use of a member that
            // can go away.
            let mut scanned = vec![false; members.len()];
            scanned[..searched].fill(true);
            // The variables that may need a scan after the queued members.
            let mut variables = Vec::new();
            let mut liveness = Liveness::new(members.len());
            let mut covers = Vec::new();
            loop {
                while let Some(member) = scan.pop() {
                    let (symbol, extent) = members[member as usize];
                    let write_only = self.write_only.contains(symbol);
                    covers.clear();
                    let mut root = false;
                    for &id in semantic.uses(symbol) {
                        if self.is_removed(id) {
                            continue;
                        }
                        let node = semantic.reference(id).node;
                        let position = order.extent(node);
                        if extent.end != 0 && extent.contains(position)
                            || write_only && self.writes.contains_key(&node)
                        {
                            continue;
                        }
                        let mut cover =
                            searched_covers.enclosing(position, |cover| !blocked[cover as usize]);
                        // The removal of a declaration in the search removes the
                        // variables in it too. A variable outside them joins the
                        // search when the traversal can remove it.
                        while cover.is_none()
                            && let Some(variable) = variable_covers
                                .enclosing(position, |cover| !blocked[cover as usize])
                        {
                            if active[variable as usize]
                                || self
                                    .container(
                                        ast,
                                        context,
                                        declarations,
                                        members[variable as usize].0,
                                    )
                                    .is_some()
                            {
                                active[variable as usize] = true;
                                cover = Some(variable);
                            } else {
                                blocked[variable as usize] = true;
                            }
                        }
                        let Some(cover) = cover else {
                            root = true;
                            break;
                        };
                        covers.push(cover);
                    }
                    if root {
                        liveness.keep(member);
                        continue;
                    }
                    for &cover in &covers {
                        liveness.add(cover, member);
                        if !scanned[cover as usize] && !liveness.stays[member as usize] {
                            scanned[cover as usize] = true;
                            variables.push(cover);
                        }
                    }
                }
                while let Some(variable) = variables.pop() {
                    if liveness.covers_removable(variable) {
                        scan.push(variable);
                        break;
                    }
                    // A later use that it covers can queue it again.
                    scanned[variable as usize] = false;
                }
                if scan.is_empty() {
                    break;
                }
            }
            let mut stays = liveness.stays;
            // A variable whose uses were not scanned stays. It covers only
            // members that stay.
            for member in searched..members.len() {
                if active[member] && !scanned[member] {
                    stays[member] = true;
                }
            }
            // The variables in the search have containers already.
            let mut changed = false;
            for (member, &(symbol, _)) in members[..searched].iter().enumerate() {
                if !stays[member]
                    && !blocked[member]
                    && self.container(ast, context, declarations, symbol).is_none()
                {
                    blocked[member] = true;
                    changed = true;
                }
            }
            if changed {
                continue;
            }
            // A declaration without a container can have one after a later
            // reduction.
            self.groups_blocked.extend(
                members
                    .iter()
                    .zip(&blocked)
                    .filter(|&(_, &blocked)| blocked)
                    .map(|(&(symbol, _), _)| symbol),
            );
            let mut queued = false;
            for (member, &(symbol, _)) in members.iter().enumerate() {
                if active[member] && !stays[member] && !blocked[member] {
                    self.unused_states[symbol.index()] = UnusedState::Pending;
                    worklist.push(symbol);
                    queued = true;
                }
            }
            return queued;
        }
    }

    /// Whether `queue_unused_groups` can find a group that it did not find
    /// when it last ran: a declaration that it tracks lost a use, or a
    /// declaration without a container has one now.
    fn groups_stale(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        pending_key: (usize, u32, usize),
    ) -> bool {
        match self.groups_checked {
            None => true,
            Some(_) if self.groups_lost_use => true,
            Some(checked) if checked != pending_key => {
                let unblocked = self
                    .groups_blocked
                    .iter()
                    .any(|&symbol| self.container(ast, context, declarations, symbol).is_some());
                if !unblocked {
                    self.groups_checked = Some(pending_key);
                }
                unblocked
            }
            Some(_) => false,
        }
    }

    /// Collects the removable bindings that `write_only` holds: `var`
    /// bindings declared by a declaration statement and written by plain
    /// writes whose values are unused. A write to a `let` binding can throw
    /// in its temporal dead zone, as in `f(() => { a = 1 }); let a`. A write
    /// whose value is used, as in `return a = b` or `(a = b).c`, keeps its
    /// binding: `collapse_vars` moves writes into such positions, and a
    /// repeated pass would remove the bindings that it leaves. Removing a
    /// write changes which value an anonymous function or class takes its
    /// name from, so `keep_fn_names` and `keep_class_names` keep the writes.
    pub(super) fn collect_write_only(
        &mut self,
        context: &Context<'_, '_>,
        var_statements: &IdSet<SymbolId>,
        writes: &[(NodeId, Write)],
    ) {
        if var_statements.is_known_empty() {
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
            if !var_statements.contains(symbol) {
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
            let declaration = semantic.declaration(semantic.symbol(symbol).declaration);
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
    /// can run: a lexical function checked by `collect_property_writes`, a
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
        let flags = semantic.symbol(symbol).flags;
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
            Container::Class(class) => class.body(ast).visit_with(&mut finder),
            Container::Effects(declarator) => {
                if let Some(init) = declarator.init(ast) {
                    // The traversal keeps the side effects of the
                    // initializer, without the reads of local bindings.
                    let mut reads = Vec::new();
                    let pure = |node| self.pure_local_read(ast, context, node);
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
        let info = context.semantic.symbol(symbol);
        if info
            .flags
            .intersects(SymbolFlags::FUNCTION | SymbolFlags::CLASS)
        {
            return None;
        }
        let declaration = context.semantic.declaration(info.declaration);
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
                .iter_symbols()
                .map(|entry| semantic.uses(entry.id).len() as u32)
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
                self.groups_lost_use = true;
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
        let info = context.semantic.symbol(symbol);
        let declaration = context.semantic.declaration(info.declaration);
        if info.flags.contains(SymbolFlags::FUNCTION) {
            return declarations
                .function(symbol, declaration.node)
                .map(|function| (Container::Function(function), false));
        }
        // The traversal inspects the members with their replaced reads.
        let replaced =
            |node: NodeId| context.globals_filter.contains(node) || self.inlined_set.contains(node);
        if info.flags.contains(SymbolFlags::CLASS) {
            let class = declarations.class(symbol, declaration.node)?;
            let effects = |expr: Expr| may_have_side_effects_with(ast, expr, &replaced);
            return (!class_members(ast, class, &effects)
                && !keeps_heritage(ast, context.semantic, class))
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
                let has_effects = if context.options.side_effects {
                    may_have_side_effects_with_calls(ast, init, &pure, &|call| {
                        let is_pure = self.is_pure_call(ast, context, declarations, call);
                        if is_pure {
                            used_pure_call.set(true);
                        }
                        is_pure
                    })
                } else {
                    may_have_side_effects_with(ast, init, &pure)
                };
                if has_effects {
                    // The initializer of a declarator in skipped code never
                    // runs. The traversal removes the declarator before it
                    // removes the skipped code, so that `hoist_vars` does not
                    // declare the name.
                    let removed = self.constant(ast, context, declarations, init).is_some();
                    return removed.then_some((container, true));
                }
                used_pure_call.get()
            }
            None => false,
        };
        Some((container, constant))
    }
}

/// Which members of `Reduction::queue_unused_groups` stay, kept up to date as
/// the search finds uses: a member stays when one of its uses is not covered,
/// or is covered by a member that stays.
struct Liveness {
    stays: Vec<bool>,
    /// The last edge of each cover in `edges`, or `u32::MAX`.
    last: Vec<u32>,
    /// The member whose use the cover of each edge covers, and the previous
    /// edge of the same cover.
    edges: Vec<(u32, u32)>,
    stack: Vec<u32>,
}

impl Liveness {
    fn new(len: usize) -> Self {
        Self {
            stays: vec![false; len],
            last: vec![u32::MAX; len],
            edges: Vec::new(),
            stack: Vec::new(),
        }
    }

    /// Records that `cover` covers a use of `member`.
    fn add(&mut self, cover: u32, member: u32) {
        if self.stays[cover as usize] {
            self.keep(member);
        } else {
            self.edges.push((member, self.last[cover as usize]));
            self.last[cover as usize] = self.edges.len() as u32 - 1;
        }
    }

    /// Marks `member` and the members whose uses it covers as staying.
    fn keep(&mut self, member: u32) {
        if self.stays[member as usize] {
            return;
        }
        self.stays[member as usize] = true;
        self.stack.push(member);
        while let Some(cover) = self.stack.pop() {
            let mut edge = self.last[cover as usize];
            while let Some(&(member, previous)) = self.edges.get(edge as usize) {
                if !self.stays[member as usize] {
                    self.stays[member as usize] = true;
                    self.stack.push(member);
                }
                edge = previous;
            }
        }
    }

    /// Whether `cover` covers a use of a member that does not stay yet.
    fn covers_removable(&self, cover: u32) -> bool {
        let mut edge = self.last[cover as usize];
        while let Some(&(member, previous)) = self.edges.get(edge as usize) {
            if !self.stays[member as usize] {
                return true;
            }
            edge = previous;
        }
        false
    }
}

/// The extents of the declarations that `Reduction::queue_unused_groups`
/// tracks, in tree order, to find the innermost one that holds a use.
struct Covers {
    /// The start of each extent, for the binary search.
    starts: Vec<u32>,
    /// The end of each extent, the index of its declaration, and the index
    /// of the innermost extent that holds it.
    entries: Vec<(u32, u32, Option<u32>)>,
}

impl Covers {
    /// The extents of `members`, which are sorted by start, except the ones
    /// that hold no references. The index of each member is `first` plus its
    /// index in `members`.
    fn new(members: &[(SymbolId, Extent)], first: u32) -> Self {
        let mut starts = Vec::with_capacity(members.len());
        let mut entries: Vec<(u32, u32, Option<u32>)> = Vec::with_capacity(members.len());
        let mut open: Vec<u32> = Vec::new();
        for (member, &(_, extent)) in members.iter().enumerate() {
            if extent.end == 0 {
                continue;
            }
            while open
                .last()
                .is_some_and(|&cover| entries[cover as usize].0 <= extent.start)
            {
                open.pop();
            }
            starts.push(extent.start);
            entries.push((extent.end, first + member as u32, open.last().copied()));
            open.push(entries.len() as u32 - 1);
        }
        Self { starts, entries }
    }

    /// The index of the declaration with the innermost extent that holds
    /// `extent` among the declarations that `accept` accepts.
    fn enclosing(&self, extent: Extent, accept: impl Fn(u32) -> bool) -> Option<u32> {
        let mut cover = self
            .starts
            .partition_point(|&start| start <= extent.start)
            .checked_sub(1)
            .map(|index| index as u32);
        while let Some(index) = cover {
            let (end, member, parent) = self.entries[index as usize];
            if extent.end <= end && accept(member) {
                return Some(member);
            }
            cover = parent;
        }
        None
    }
}

/// Whether `init` is a function or a class, which `Reduction::queue_unused_groups`
/// can remove with the declarations that use it.
pub(super) fn is_function_or_class(ast: &Ast<'_>, init: Option<Expr>) -> bool {
    init.is_some_and(|init| {
        matches!(
            ast.expr_data(skip_parentheses(ast, init)),
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) | ExprData::Class(_)
        )
    })
}

/// Whether the class created at `node` is outside strict code.
fn in_sloppy_code(semantic: &Semantic<'_>, node: NodeId) -> bool {
    semantic
        .scope_of(node)
        .and_then(|scope| semantic.scope(scope).parent)
        .is_none_or(|parent| !semantic.scope(parent).flags.contains(ScopeFlags::STRICT))
}

/// Whether the heritage of `class` keeps the class: removing the class
/// would move code other than reads out of strict code, see
/// `effects::heritage_runs_code`, or would leave a read of the name of a
/// class expression, as in `class C extends f(() => C) {}`, which a direct
/// `eval` can make too.
pub(in crate::compress) fn keeps_heritage(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    class: Class,
) -> bool {
    let Some(heritage) = class.super_class(ast) else {
        return false;
    };
    if in_sloppy_code(semantic, class.node_id()) && heritage_runs_code(ast, heritage) {
        return true;
    }
    let Some(symbol) = class
        .id(ast)
        .and_then(|binding| semantic.symbol_of(binding.node_id()))
    else {
        return false;
    };
    let mut finder = HeritageReads {
        ast,
        semantic,
        symbol,
        found: false,
    };
    heritage.visit_with(&mut finder);
    finder.found
}

struct HeritageReads<'a, 'b> {
    ast: &'b Ast<'a>,
    semantic: &'b Semantic<'a>,
    symbol: SymbolId,
    found: bool,
}

impl<'a> Visit<'a> for HeritageReads<'a, '_> {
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
        if !self.found
            && let Some(id) = self.semantic.reference_of(node.node_id())
            && self.semantic.reference(id).symbol == Some(self.symbol)
        {
            self.found = true;
        }
    }

    #[inline]
    fn visit_jsx_identifier(&mut self, node: JsxIdentifier) {
        if !self.found
            && let Some(id) = self.semantic.reference_of(node.node_id())
            && self.semantic.reference(id).symbol == Some(self.symbol)
        {
            self.found = true;
        }
    }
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
                && !keeps_heritage(ast, finder.semantic, class) =>
        {
            class.body(ast).visit_with(finder);
            if let Some(heritage) = class.super_class(ast) {
                dropped_parts(ast, heritage, options, finder, pure, reads);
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
            let mut values = Vec::new();
            for id in object.properties(ast).iter() {
                let ObjectPropertyKindData::ObjectProperty(property) =
                    ast.object_property_kind_data(ast.get_node_in_sub_range(id))
                else {
                    return;
                };
                if let PropertyKeyData::Expr(key) = ast.property_key_data(property.key(ast))
                    && Value::of(ast, key).is_none()
                {
                    return;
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
                        || keeps_heritage(ast, finder.semantic, class))
                {
                    return;
                }
                values.push(value);
            }
            for value in values {
                dropped_parts(ast, value, options, finder, pure, reads);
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
    let info = semantic.symbol(symbol);
    let flags = info.flags;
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
    let declaration = semantic.declaration(info.declaration);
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
                    !declarations.blocks_function(ast, info.name)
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
            (!declarations.blocks_function(ast, info.name)).then(|| RemovableKind::Trackable {
                extent: context.order.extent(class.body(ast).node_id()),
            })
        }
        _ => removable_kind_overflow(
            ast,
            context,
            declarations,
            symbol,
            info.name,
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
