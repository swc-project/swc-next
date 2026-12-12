//! Unused declaration, write-only assignment, and dropped-effect analysis (`unused`).
//!
//! Eliminates unreferenced declarations and write-only assignments while
//! preserving observable initializer and right-hand-side effects.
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

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    ArgumentData, Ast, CallExpression, Class, Expr, ExprData, Function, IdentifierReference,
    JsxIdentifier, NodeId, NodeKind, ObjectPropertyKindData, PropertyKeyData, PropertyKind, Stmt,
    SymbolId, VariableDeclarator, VariableKind, Visit, VisitWith,
};
use swc_next_ecma_semantic::{
    Declaration, NameResolution, ReferenceId, Semantic, Symbol, SymbolFlags, scope::ScopeKind,
};

use super::{
    Context, Declarations, Declarator, Reduction, References,
    declarations::{
        DECL_INDEX_MASK, DECL_TAG_CLASS, DECL_TAG_DECLARATOR, DECL_TAG_FUNC_DECLARATOR,
        DECL_TAG_FUNCTION, DECL_TAG_MASK, Write,
    },
    eval::may_become_constant,
    in_nested_code,
};
use crate::{
    CompressOptions,
    compress::{
        effects::{
            class_members, heritage_runs_code, may_have_side_effects, may_have_side_effects_with,
            pure_arguments,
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

/// Compact `u32` state encoding for `Reduction::unused_states`, indexed by
/// `SymbolId`.
///
/// - `UNUSED_NONE`: not a trackable removable declaration, or already removed.
/// - `UNUSED_LAZY_UNCOUNTED`: at least one live use outside its declaration
///   extent; exact count not computed yet.
/// - `UNUSED_PENDING`: zero live uses outside its declaration extent, waiting
///   for its container to be evaluated.
/// - `UNUSED_EFFECTS_READY`: materialized as `Container::Effects`, zero live
///   uses remaining.
/// - `UNUSED_LAZY_BASE..UNUSED_EFFECTS_BIT`: lazy with exact `outside = state - 3`
///   remaining live uses outside its declaration extent.
/// - `>= UNUSED_EFFECTS_BIT`: materialized as `Container::Effects` with
///   `outside = state & !UNUSED_EFFECTS_BIT` remaining live uses.
pub(super) const UNUSED_NONE: u32 = 0;
const UNUSED_LAZY_UNCOUNTED: u32 = 1;
const UNUSED_PENDING: u32 = 2;
const UNUSED_EFFECTS_READY: u32 = 3;
const UNUSED_LAZY_BASE: u32 = 4;
const UNUSED_EFFECTS_BIT: u32 = 1 << 31;

/// Classification of a symbol that `unused` can remove.
pub(super) enum RemovableKind {
    /// A function or class declaration that can be removed, with the maximum
    /// extent whose references its removal drops.
    Trackable { extent: Extent },
    /// A variable declaration statement that can be removed or extracted.
    TrackableVar {
        declaration: Declaration,
        declarator: Declarator,
        is_function_init: bool,
    },
    /// A loop-head variable declarator: counted in `Reduction::removable`,
    /// but never removed or extracted by `remove_unused`.
    LoopHead,
}

#[inline]
fn trackable_extent(declarations: &Declarations, symbol: SymbolId) -> Extent {
    let raw = declarations.symbol_decls[symbol.index()];
    let idx = (raw & DECL_INDEX_MASK) as usize;
    match raw & DECL_TAG_MASK {
        DECL_TAG_DECLARATOR | DECL_TAG_FUNC_DECLARATOR => {
            declarations.declarator_list[idx].1.extent
        }
        DECL_TAG_FUNCTION => declarations.function_list[idx].extent,
        DECL_TAG_CLASS => declarations.class_list[idx].2,
        _ => Extent::default(),
    }
}

impl Reduction {
    /// Removes declarations without uses, and declarations whose uses are
    /// all in removed code or in the declaration itself, iterated to a fixed
    /// point. Each reference in removed code is visited once.
    pub(super) fn remove_unused(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let semantic = context.semantic;
        let order = context.order;
        let trackable = std::mem::take(&mut self.trackable);
        if !trackable.is_empty() {
            let len = trackable.last().map_or(0, |(symbol, _)| symbol.index() + 1);
            self.unused_states = vec![UNUSED_NONE; len];
            if self.removed_count == 0 {
                for (symbol, ref_extent) in trackable {
                    let uses = semantic.uses(symbol);
                    if uses.is_empty() {
                        self.unused_states[symbol.index()] = UNUSED_PENDING;
                        self.pending.push(symbol);
                        continue;
                    }
                    let max_inside = ref_extent.end.saturating_sub(ref_extent.start) as usize;
                    let has_outside = if self.write_only.contains(symbol) {
                        if max_inside == 0 {
                            uses.iter().rev().any(|&id| !self.write_refs.contains(id))
                        } else {
                            uses.iter().rev().any(|&id| {
                                !self.write_refs.contains(id)
                                    && !ref_extent
                                        .contains_start(order.start(semantic.reference(id).node))
                            })
                        }
                    } else if uses.len() > max_inside {
                        true
                    } else {
                        uses.iter().any(|&id| {
                            !ref_extent.contains_start(order.start(semantic.reference(id).node))
                        })
                    };
                    if has_outside {
                        self.unused_states[symbol.index()] = UNUSED_LAZY_UNCOUNTED;
                    } else {
                        self.unused_states[symbol.index()] = UNUSED_PENDING;
                        self.pending.push(symbol);
                    }
                }
            } else {
                for (symbol, ref_extent) in trackable {
                    let uses = semantic.uses(symbol);
                    if uses.is_empty() {
                        self.unused_states[symbol.index()] = UNUSED_PENDING;
                        self.pending.push(symbol);
                        continue;
                    }
                    let empty_ref_extent = ref_extent.start >= ref_extent.end;
                    let has_outside = if self.write_only.contains(symbol) {
                        if empty_ref_extent {
                            uses.iter()
                                .rev()
                                .any(|&id| !self.is_removed(id) && !self.write_refs.contains(id))
                        } else {
                            uses.iter().rev().any(|&id| {
                                !self.is_removed(id)
                                    && !self.write_refs.contains(id)
                                    && !ref_extent
                                        .contains_start(order.start(semantic.reference(id).node))
                            })
                        }
                    } else if empty_ref_extent {
                        uses.iter().any(|&id| !self.is_removed(id))
                    } else {
                        uses.iter().any(|&id| {
                            !self.is_removed(id)
                                && !ref_extent
                                    .contains_start(order.start(semantic.reference(id).node))
                        })
                    };
                    if has_outside {
                        self.unused_states[symbol.index()] = UNUSED_LAZY_UNCOUNTED;
                    } else {
                        self.unused_states[symbol.index()] = UNUSED_PENDING;
                        self.pending.push(symbol);
                    }
                }
            }
        }

        let mut worklist = std::mem::take(&mut self.pending);
        worklist.append(&mut self.ready);
        let mut next_pending = Vec::new();
        while let Some(symbol) = worklist.pop() {
            let state = self.unused_states[symbol.index()];
            let container = match state {
                UNUSED_EFFECTS_READY => {
                    let declaration = semantic.declaration(semantic.symbol(symbol).declaration);
                    declarations
                        .declarator(symbol, declaration.node)
                        .map(|declarator| declarator.node)
                        .filter(|declarator| !self.dead.contains(declarator.node_id()))
                        .map(Container::Effects)
                }
                UNUSED_PENDING => {
                    let Some((container, _)) = self
                        .container(ast, context, declarations, symbol)
                        .or_else(|| self.effects_container(ast, context, declarations, symbol))
                    else {
                        next_pending.push(symbol);
                        continue;
                    };
                    if let Container::Effects(_) = container {
                        let write_only = self.write_only.contains(symbol);
                        let live = self
                            .live_uses(semantic, symbol)
                            .filter(|&id| !(write_only && self.write_refs.contains(id)))
                            .count();
                        if live > 0 {
                            self.unused_states[symbol.index()] = UNUSED_EFFECTS_BIT | (live as u32);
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
                _ => continue,
            };
            self.unused_states[symbol.index()] = UNUSED_NONE;
            if !self.removed_symbols.insert(symbol) {
                continue;
            }
            if let Some(container) = container {
                self.remove_references(ast, context, declarations, container, &mut worklist);
            }
            if self.write_only.contains(symbol) {
                self.drop_writes(ast, context, declarations, symbol, &mut worklist);
            }
        }
        self.pending = next_pending;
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
        let semantic = context.semantic;
        let mut used_writes = IdSet::default();
        for &(node, write) in writes {
            let Some(id) = semantic.reference_of(node) else {
                continue;
            };
            let reference = semantic.reference(id);
            match reference.resolution() {
                NameResolution::Resolved(symbol) => {
                    if var_statements.contains(symbol) {
                        if write.unused {
                            self.write_only.insert(symbol);
                            self.write_refs.insert(id);
                        } else {
                            used_writes.insert(symbol);
                        }
                    }
                }
                NameResolution::Uncertain { .. } => {
                    let mut matched_unused = false;
                    for symbol in semantic.reference_candidates(id) {
                        if !var_statements.contains(symbol) {
                            continue;
                        }
                        if write.unused {
                            self.write_only.insert(symbol);
                            matched_unused = true;
                        } else {
                            used_writes.insert(symbol);
                        }
                    }
                    if matched_unused {
                        self.write_refs.insert(id);
                    }
                }
                NameResolution::Unresolved => {}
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
                for symbol in semantic.reference_candidates(id) {
                    if self.removable.contains(symbol) {
                        candidates.insert(symbol);
                        matched = true;
                    }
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
                    self.write_refs.insert(id);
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
        let NameResolution::Resolved(symbol) = reference.resolution() else {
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
        && semantic.declarations(symbol).all(|declaration| {
            !declaration
                .flags
                .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
                || parameters_end(ast, semantic, context.order, declaration.scope)
                    .is_some_and(|end| end == 0 || context.order.start(node) >= end)
        })
    }

    /// Records the writes of the removed `symbol` in `dropped_writes`, and
    /// removes the reads that the traversal drops with the values of the
    /// live writes: all reads in a value without side effects, and the reads
    /// in the dropped parts of other values; see `dropped_parts`.
    pub(super) fn drop_writes(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
        worklist: &mut Vec<SymbolId>,
    ) {
        let semantic = context.semantic;
        if !self.writes_built {
            self.writes_built = true;
            for &(node, write) in &declarations.writes {
                if write.unused
                    && let Some(id) = semantic.reference_of(node)
                    && self.write_refs.contains(id)
                {
                    self.writes.insert(node, write);
                }
            }
        }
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
                context.globals_set.contains(node)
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
                    self.pure_local_read(ast, context, node) && !context.globals_set.contains(node)
                };
                dropped_parts(ast, value, context.options, &mut finder, &pure, &mut reads);
                for read in reads {
                    self.dropped_reads.insert(read);
                }
                for id in finder.found {
                    self.remove_reference(context, declarations, id, worklist);
                }
                continue;
            }
            value.visit_with(&mut finder);
            for id in finder.found {
                self.dropped_reads.insert(semantic.reference(id).node);
                self.remove_reference(context, declarations, id, worklist);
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
        declarations: &Declarations,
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
            self.remove_reference(context, declarations, id, worklist);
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
            && !may_become_constant(ast, context, init)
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
        declarations: &Declarations,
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
        match reference.resolution() {
            NameResolution::Resolved(symbol) => self.live_uses[symbol.index()] -= 1,
            // The reference is a use of each candidate.
            NameResolution::Uncertain { .. } => {
                for symbol in semantic.reference_candidates(id) {
                    self.live_uses[symbol.index()] -= 1;
                }
            }
            NameResolution::Unresolved => {}
        }
        if let Some(lost) = &mut self.lost_uses {
            match reference.resolution() {
                NameResolution::Resolved(symbol) => {
                    lost.insert(symbol);
                }
                // The reference is a use of each candidate.
                NameResolution::Uncertain { .. } => self.lost_uses = None,
                NameResolution::Unresolved => {}
            }
        }
        if !reference.flags.is_read_only() && self.dormant_written.is_some() {
            match reference.resolution() {
                NameResolution::Resolved(symbol) => {
                    self.maybe_queue_written_promotion(semantic, symbol);
                }
                NameResolution::Uncertain { .. } => {
                    for symbol in semantic.reference_candidates(id) {
                        self.maybe_queue_written_promotion(semantic, symbol);
                    }
                }
                NameResolution::Unresolved => {}
            }
        }
        let Some(target) = reference.symbol else {
            return;
        };
        let Some(&state) = self.unused_states.get(target.index()) else {
            return;
        };
        if state == UNUSED_NONE || state == UNUSED_PENDING || state == UNUSED_EFFECTS_READY {
            return;
        }
        if state & UNUSED_EFFECTS_BIT != 0 {
            if self.write_only.contains(target) && self.write_refs.contains(id) {
                return;
            }
            let remaining = (state & !UNUSED_EFFECTS_BIT) - 1;
            if remaining == 0 {
                self.unused_states[target.index()] = UNUSED_EFFECTS_READY;
                worklist.push(target);
            } else {
                self.unused_states[target.index()] = UNUSED_EFFECTS_BIT | remaining;
            }
            return;
        }
        let write_only = self.write_only.contains(target);
        if write_only && self.write_refs.contains(id) {
            return;
        }
        let extent = trackable_extent(declarations, target);
        if extent.contains_start(context.order.start(reference.node)) {
            return;
        }
        // The count is taken when a use is first removed, after this one.
        let remaining = if state == UNUSED_LAZY_UNCOUNTED {
            semantic
                .uses(target)
                .iter()
                .filter(|&&use_id| {
                    !self.removed_references.contains(use_id)
                        && !(write_only && self.write_refs.contains(use_id))
                        && !extent
                            .contains_start(context.order.start(semantic.reference(use_id).node))
                })
                .count() as u32
        } else {
            state - UNUSED_LAZY_BASE
        };
        if remaining == 0 {
            self.unused_states[target.index()] = UNUSED_PENDING;
            worklist.push(target);
        } else {
            self.unused_states[target.index()] = UNUSED_LAZY_BASE + (remaining - 1);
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
            |node: NodeId| context.globals_set.contains(node) || self.inlined_set.contains(node);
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
            Some(init) if may_have_side_effects_with(ast, init, &pure) => {
                if self.constant(ast, context, declarations, init).is_none() {
                    // The initializer of a declarator in skipped code never
                    // runs. The traversal removes the declarator before it
                    // removes the skipped code, so that `hoist_vars` does not
                    // declare the name.
                    return self
                        .dead
                        .contains(declarator.node.node_id())
                        .then_some((container, true));
                }
                true
            }
            _ => false,
        };
        Some((container, constant))
    }
}

/// Whether the class created at `node` is outside strict code.
fn in_sloppy_code(semantic: &Semantic<'_>, node: NodeId) -> bool {
    semantic
        .scope_of(node)
        .and_then(|scope| semantic.scope(scope).parent)
        .is_none_or(|parent| !semantic.scope(parent).flags.strict)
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
            && self.semantic.reference(id).resolution() == NameResolution::Resolved(self.symbol)
        {
            self.found = true;
        }
    }

    #[inline]
    fn visit_jsx_identifier(&mut self, node: JsxIdentifier) {
        if !self.found
            && let Some(id) = self.semantic.reference_of(node.node_id())
            && self.semantic.reference(id).resolution() == NameResolution::Resolved(self.symbol)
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

/// Classifies `symbol` if it is a local function declaration, class
/// declaration, or variable declared once with a single name.
///
/// The caller has already verified `raw != DECL_EMPTY && raw != DECL_OVERFLOW`
/// and `context.in_function.contains(symbol)`.
pub(super) fn removable_kind(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    declarations: &Declarations,
    symbol: SymbolId,
    info: Symbol,
    raw: u32,
) -> Option<RemovableKind> {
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
    let semantic = context.semantic;
    if semantic.declaration_ids(symbol).len() != 1 {
        return None;
    }
    let declaration = semantic.declaration(info.declaration);
    let tag = raw & DECL_TAG_MASK;
    let idx = (raw & DECL_INDEX_MASK) as usize;
    if flags.contains(SymbolFlags::FUNCTION) {
        if tag != DECL_TAG_FUNCTION {
            return None;
        }
        let scope = semantic.scope(declaration.scope);
        // A function in a block can also bind a name in the function scope.
        // The name of a function that is the body of an `if` is declared in
        // the function's own scope.
        if !matches!(
            scope.kind,
            ScopeKind::Function | ScopeKind::FunctionBody | ScopeKind::Global | ScopeKind::Module
        ) {
            return None;
        }
        let entry = declarations.function_list[idx];
        let function = entry.function?;
        return (entry.binding == declaration.node && scope.node != function.node_id()).then(
            || RemovableKind::Trackable {
                // `extent.start` is the function tick and `extent.start + 1` is
                // its binding identifier tick; references can only start at `+ 2`.
                extent: Extent {
                    start: entry.extent.start + 2,
                    end: entry.extent.end,
                },
            },
        );
    }
    if flags.contains(SymbolFlags::CLASS) {
        if tag != DECL_TAG_CLASS {
            return None;
        }
        let (recorded, _, body_extent) = declarations.class_list[idx];
        return (recorded == declaration.node && !declarations.blocks_function(ast, info.name))
            .then(|| RemovableKind::Trackable {
                // `body_extent.start` is the `ClassBody` tick; references can
                // only start at `+ 1`.
                extent: Extent {
                    start: body_extent.start + 1,
                    end: body_extent.end,
                },
            });
    }
    if tag != DECL_TAG_DECLARATOR && tag != DECL_TAG_FUNC_DECLARATOR {
        return None;
    }
    let (recorded, declarator) = declarations.declarator_list[idx];
    if recorded != declaration.node {
        return None;
    }
    let removable = match declarator.kind {
        VariableKind::Var => true,
        VariableKind::Let | VariableKind::Const => !declarations.blocks_function(ast, info.name),
        _ => false,
    };
    if !removable {
        return None;
    }
    if declarator.is_loop_head() {
        Some(RemovableKind::LoopHead)
    } else {
        Some(RemovableKind::TrackableVar {
            declaration,
            declarator,
            is_function_init: tag == DECL_TAG_FUNC_DECLARATOR,
        })
    }
}
