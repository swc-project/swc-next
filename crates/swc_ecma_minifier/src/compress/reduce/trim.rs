//! Trailing parameter and pure call-argument trimming during reduction.
//!
//! Computes unused trailing parameters (`keep_fargs: false` and `iife_params`)
//! and pure call arguments that can be dropped without affecting evaluation.
//!
//! ```js
//! // Before
//! function f(x) {
//!   function g(a, unused) {
//!     return a;
//!   }
//!   return [g(x, 1), g(x, 2)];
//! }
//!
//! // After
//! function f(x) {
//!   function g(a) {
//!     return a;
//!   }
//!   return [g(x), g(x)];
//! }
//! ```

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    ArgumentData, Ast, CallExpression, Expr, ExprData, NodeId, NodeKind, SymbolId, VisitWith,
};
use swc_next_ecma_semantic::{ReferenceId, SymbolFlags};

use super::{Context, Declarations, Reduction, References};
use crate::{
    compress::{
        effects::may_have_side_effects_with,
        is_initialized, parameters, parameters_end,
        value::{has_spread, skip_parentheses},
    },
    id_set::IdSet,
};

/// What `Reduction::trim_call_arguments` knows about a function declaration.
#[derive(Clone, Copy)]
struct TrimFunction {
    params: parameters::ParamList,
    /// The number of leading parameters that are left when the trailing
    /// unused ones are dropped, without regard to dynamic lookup. A parameter
    /// that is unused stays unused, so a later search starts here.
    needed: u32,
    eligible: TrimEligible,
}

/// The number of arguments of a function whose calls keep all arguments.
const TRIM_NO_LIMIT: u32 = u32::MAX;

/// Whether the calls of a function can lose arguments.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TrimEligible {
    /// Not checked yet. The check reads every use of the function, so it
    /// waits for a call that has arguments to drop.
    Unknown,
    No,
    Yes {
        /// Whether dynamic lookup can see the parameters.
        check_dynamic: bool,
    },
}

#[derive(Clone, Copy)]
struct TrimCall {
    ref_id: ReferenceId,
    symbol: SymbolId,
    /// The index of the function in `TrimState::functions`.
    function: u32,
    call: CallExpression,
    arg_len: u32,
}

/// Cached preliminary IIFE parameter-trimming results carried from the
/// pre-move loop into the first post-move iteration when `keep_fargs` is set.
pub(super) struct PrelimIifeData {
    pub(super) kept: FxHashMap<NodeId, parameters::Kept>,
    pub(super) undefined: Vec<(NodeId, SymbolId)>,
    pub(super) trimmed_args: FxHashMap<NodeId, parameters::TrimmedArgs>,
}

pub(super) enum PrelimIife {
    None,
    /// Preliminary IIFE calls were inspected and produced no parameter or
    /// argument trims.
    Empty,
    NonEmpty(Box<PrelimIifeData>),
}

/// The calls whose callee is a function that moves to that use.
#[derive(Default)]
pub(super) struct MovedCalls {
    /// Calls to moved function declarations whose parameters live in
    /// `Declarations::param_symbols`.
    pub(super) declared: Vec<parameters::Iife>,
    /// Calls to moved function expressions or arrow functions whose
    /// parameters live in `symbols`.
    pub(super) exprs: Vec<parameters::Iife>,
    /// The list that holds the parameters of `exprs`.
    pub(super) symbols: Vec<u32>,
}

impl MovedCalls {
    #[inline]
    pub(super) fn is_empty(&self) -> bool {
        self.declared.is_empty() && self.exprs.is_empty()
    }
}

/// Side effects observed while removing references inside dropped arguments.
#[derive(Default, Clone, Copy)]
pub(super) struct DroppedEffects {
    /// Whether any newly removed reference can affect `Reduction::inline`.
    pub(super) affects_inline: bool,
    /// Whether any parameter symbol lost its last live use.
    pub(super) param_became_unused: bool,
}

/// Reusable state across `Reduction::trim_call_arguments` calls within one
/// `Reduction::build`.
pub(super) struct TrimState {
    /// By the index of the function in `Declarations::function_list`.
    functions: Vec<TrimFunction>,
    /// The most arguments that a call of each function can have without
    /// arguments to drop, by the same index. Dynamic lookup can only raise
    /// the limit, so the calls within the limit are skipped without it.
    limits: Vec<u32>,
    /// Calls whose argument count exceeded their function's limit on some
    /// iteration.
    hot_calls: Vec<TrimCall>,
    /// Whether `callee_calls` and `sequence_callee_calls` have been scanned
    /// once to populate `hot_calls`.
    scanned: bool,
    /// Whether `declarations.iife_calls` has been scanned once to classify
    /// `hot_iifes` and `pending_iifes`.
    iife_scanned: bool,
    /// Indices into `Declarations::iife_calls` whose arguments already exceeded
    /// their needed parameter count, paired with `check_dynamic`.
    hot_iifes: Vec<(u32, bool)>,
    /// Indices into `Declarations::iife_calls` that could still become trimmable
    /// if a named parameter loses its last live use.
    pending_iifes: Vec<u32>,
    /// `Reduction::removed_count` when `limits` and IIFE classifications were
    /// last updated.
    last_removed_count: usize,
}

impl TrimState {
    pub(super) fn new(declarations: &Declarations) -> Self {
        let functions: Vec<_> = if declarations.callee_calls.is_empty()
            && declarations.sequence_callee_calls.is_empty()
        {
            Vec::new()
        } else {
            declarations
                .function_list
                .iter()
                .map(|&(_, _, params)| TrimFunction {
                    params,
                    needed: params.len() as u32,
                    // A rest parameter that is not a name takes every argument.
                    eligible: if params.rest() == Some(None) {
                        TrimEligible::No
                    } else {
                        TrimEligible::Unknown
                    },
                })
                .collect()
        };
        Self {
            limits: vec![TRIM_NO_LIMIT; functions.len()],
            functions,
            hot_calls: Vec::new(),
            scanned: false,
            iife_scanned: false,
            hot_iifes: Vec::new(),
            pending_iifes: Vec::new(),
            last_removed_count: usize::MAX,
        }
    }

    /// Advances `last_removed_count` past references removed solely by
    /// `remove_dropped_arg_references` when no parameter symbol became unused,
    /// avoiding a redundant full scan of `functions` and `pending_iifes` on
    /// the next iteration.
    #[inline]
    pub(super) fn note_dropped_args(
        &mut self,
        before: usize,
        after: usize,
        param_became_unused: bool,
    ) {
        if !param_became_unused
            && (self.scanned || self.iife_scanned)
            && self.last_removed_count == before
        {
            self.last_removed_count = after;
        }
    }

    /// Scans `callee_calls` and `sequence_callee_calls` once on the first
    /// pass, recording only calls whose argument count exceeds their
    /// function's current limit into `hot_calls`.
    fn collect_hot_calls(
        &mut self,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        reduction: &Reduction,
    ) {
        self.collect_hot_calls_from(&declarations.callee_calls, context, declarations, reduction);
        if !declarations.sequence_callee_calls.is_empty() {
            self.collect_hot_calls_from(
                &declarations.sequence_callee_calls,
                context,
                declarations,
                reduction,
            );
        }
    }

    fn collect_hot_calls_from(
        &mut self,
        slice: &[super::declarations::CalleeCall],
        context: &Context<'_, '_>,
        declarations: &Declarations,
        reduction: &Reduction,
    ) {
        let semantic = context.semantic;
        let has_removed = reduction.has_removed();
        for &call in slice {
            let arg_len = call.arguments();
            if arg_len == 0 || call.is_optional() {
                continue;
            }
            let Some(ref_id) = semantic.reference_of(call.callee) else {
                continue;
            };
            let Some(symbol) = semantic.reference(ref_id).symbol else {
                continue;
            };
            let Some(function) = declarations.function_index(symbol) else {
                continue;
            };
            if arg_len <= self.limits[function]
                || (has_removed && reduction.is_removed(ref_id))
                || reduction.removed_symbols.contains(symbol)
            {
                continue;
            }
            self.hot_calls.push(TrimCall {
                ref_id,
                symbol,
                function: function as u32,
                call: call.call,
                arg_len,
            });
        }
    }

    /// Appends newly qualifying calls for functions whose limit decreased
    /// since the previous iteration. `decreased` is sorted by function index
    /// and stores `(function_index, old_limit)`.
    fn collect_decreased_calls(
        &mut self,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        reduction: &Reduction,
        decreased: &[(usize, u32)],
    ) {
        let semantic = context.semantic;
        let has_removed = reduction.has_removed();
        let mut wanted = IdSet::default();
        let mut any_wanted = false;
        let has_seq = !declarations.sequence_callee_calls.is_empty();
        for &(index, _) in decreased {
            let (name, Some(_), _) = declarations.function_list[index] else {
                continue;
            };
            let Some(symbol) = semantic.symbol_of(name) else {
                continue;
            };
            if reduction.removed_symbols.contains(symbol) {
                continue;
            }
            for &use_id in semantic.uses(symbol) {
                if has_removed && reduction.is_removed(use_id) {
                    continue;
                }
                let node = semantic.reference(use_id).node;
                if has_seq || declarations.callees.contains(node) {
                    wanted.insert(node);
                    any_wanted = true;
                }
            }
        }
        if !any_wanted {
            return;
        }
        for call in declarations
            .callee_calls
            .iter()
            .chain(&declarations.sequence_callee_calls)
        {
            let arg_len = call.arguments();
            if arg_len == 0 || call.is_optional() || !wanted.contains(call.callee) {
                continue;
            }
            let Some(ref_id) = semantic.reference_of(call.callee) else {
                continue;
            };
            if has_removed && reduction.is_removed(ref_id) {
                continue;
            }
            let Some(symbol) = semantic.reference(ref_id).symbol else {
                continue;
            };
            let Some(function) = declarations.function_index(symbol) else {
                continue;
            };
            let Ok(pos) = decreased.binary_search_by_key(&function, |&(idx, _)| idx) else {
                continue;
            };
            let old_limit = decreased[pos].1;
            if arg_len <= self.limits[function] || arg_len > old_limit {
                continue;
            }
            self.hot_calls.push(TrimCall {
                ref_id,
                symbol,
                function: function as u32,
                call: call.call,
                arg_len,
            });
        }
    }

    /// Whether the calls of the function at `index` can lose the arguments
    /// of its unused trailing parameters.
    fn eligible(
        context: &Context<'_, '_>,
        declarations: &Declarations,
        params: parameters::ParamList,
        index: usize,
    ) -> TrimEligible {
        let semantic = context.semantic;
        let (name, Some(function), _) = declarations.function_list[index] else {
            return TrimEligible::No;
        };
        let Some(symbol) = semantic.symbol_of(name) else {
            return TrimEligible::No;
        };
        let flags = semantic.symbol_flags(symbol);
        if !flags.contains(SymbolFlags::FUNCTION)
            || flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
            || !context.in_function.contains(symbol)
            || context.dynamic.contains(semantic, symbol)
            || context.own_arguments.contains(function.node_id())
        {
            return TrimEligible::No;
        }
        // Without dynamic lookup, no scope is visible to it.
        let check_dynamic = !context.dynamic.is_empty()
            && match semantic.scope_of(function.node_id()) {
                Some(scope) => {
                    if context.dynamic.is_visible(scope) {
                        return TrimEligible::No;
                    }
                    false
                }
                None => true,
            };
        let mut decls = semantic.declarations(symbol);
        let (Some(declaration), None) = (decls.next(), decls.next()) else {
            return TrimEligible::No;
        };
        if declaration.node != name
            || context.not_read_only.contains(symbol)
            || check_dynamic
                && params
                    .rest()
                    .flatten()
                    .is_some_and(|rest| context.dynamic.contains(semantic, rest))
        {
            return TrimEligible::No;
        }
        TrimEligible::Yes { check_dynamic }
    }
}

impl Reduction {
    /// Collects the calls whose callee is a function that `decide_moves`
    /// moved to that use.
    pub(super) fn collect_moved_calls(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) -> MovedCalls {
        let mut moved = MovedCalls::default();
        let Some((use_nodes, uses)) = self.moved.moved_uses() else {
            return moved;
        };
        let semantic = context.semantic;
        moved
            .declared
            .reserve(uses.len().min(declarations.callee_calls.len()));
        for callee_call in &declarations.callee_calls {
            if !use_nodes.contains(callee_call.callee) {
                continue;
            }
            let Some(&function) = uses.get(&callee_call.callee) else {
                continue;
            };
            let call = callee_call.call;
            let arguments = callee_call.arguments();
            // The parameters of a moved function declaration are already in
            // `declarations.param_symbols`. Look up via the sequential
            // `callee` reference rather than touching the function's AST node.
            let declared = semantic
                .reference_of(callee_call.callee)
                .and_then(|id| semantic.reference(id).symbol)
                .and_then(|symbol| declarations.function_index(symbol))
                .map(|index| declarations.function_list[index])
                .filter(|(_, declared, _)| {
                    declared.is_some_and(|declared| declared.node_id() == function.node_id())
                });
            let recursive = self.moved.is_recursive(function.node_id());
            if let Some((_, _, params)) = declared {
                if arguments > 0 || params.len() > 0 || params.has_rest() {
                    moved.declared.push(parameters::Iife::moved(
                        call,
                        function.node_id(),
                        params,
                        arguments,
                        recursive,
                    ));
                }
                continue;
            }
            if let Some(mut iife) =
                parameters::Iife::read(ast, semantic, call, function, &mut moved.symbols)
                && (arguments > 0 || iife.list.len() > 0 || iife.list.has_rest())
            {
                if recursive {
                    iife.mark_recursive();
                }
                moved.exprs.push(iife);
            }
        }
        moved
    }

    /// Applies cached preliminary IIFE parameter-trimming results and merges
    /// any newly moved calls without re-inspecting `declarations.iife_calls`.
    #[expect(clippy::too_many_arguments)]
    pub(super) fn apply_prelim_iife(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        prelim: Option<PrelimIifeData>,
        moved_calls: &MovedCalls,
        trimmed_args: &mut FxHashMap<NodeId, parameters::TrimmedArgs>,
        dropped_args: &mut Vec<Expr>,
        shorthand_values: &mut Option<IdSet<NodeId>>,
    ) -> FxHashMap<NodeId, parameters::Kept> {
        let (mut kept, iife_undefined) = match prelim {
            Some(data) => {
                *trimmed_args = data.trimmed_args;
                (data.kept, data.undefined)
            }
            None => (FxHashMap::default(), Vec::new()),
        };
        let moved_undefined = if moved_calls.is_empty() {
            Vec::new()
        } else {
            let (moved_kept, moved_undefined) = parameters::trailing_parameters(
                ast,
                Some(parameters::Calls {
                    iife: &[],
                    moved_declared: &moved_calls.declared,
                    symbols: &declarations.param_symbols,
                    moved: &moved_calls.exprs,
                    moved_symbols: &moved_calls.symbols,
                    iife_only: true,
                }),
                context,
                &|symbol| self.is_used(context.semantic, symbol),
                &|expr| self.expr_is_pure(ast, context, expr),
                trimmed_args,
                dropped_args,
                shorthand_values,
            );
            if kept.is_empty() {
                kept = moved_kept;
            } else {
                kept.extend(moved_kept);
            }
            moved_undefined
        };
        if !iife_undefined.is_empty() || !moved_undefined.is_empty() {
            let mut output = parameters::InlinedOutput {
                values: &mut self.inlined,
                nodes: &mut self.inlined_set,
                order: &mut self.inlined_order,
                recheck_extents: context
                    .options
                    .dead_code
                    .then_some(&mut self.recheck_extents),
            };
            parameters::apply_undefined(context, iife_undefined, &mut output);
            parameters::apply_undefined(context, moved_undefined, &mut output);
        }
        kept
    }

    /// Decides the parameters that each function keeps, adds the reads of
    /// removed parameters that hold `undefined` to `inlined`, and records
    /// removed middle IIFE arguments in `trimmed_args` and `dropped_args`.
    #[expect(clippy::too_many_arguments)]
    pub(super) fn trailing_parameters(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        moved_calls: &MovedCalls,
        trimmed_args: &mut FxHashMap<NodeId, parameters::TrimmedArgs>,
        dropped_args: &mut Vec<Expr>,
        shorthand_values: &mut Option<IdSet<NodeId>>,
    ) -> FxHashMap<NodeId, parameters::Kept> {
        if !context.options.iife_params && context.options.keep_fargs {
            return FxHashMap::default();
        }
        // A function that moves to a call is called immediately.
        let calls = parameters::Calls {
            iife: &declarations.iife_calls,
            moved_declared: &moved_calls.declared,
            symbols: &declarations.param_symbols,
            moved: &moved_calls.exprs,
            moved_symbols: &moved_calls.symbols,
            iife_only: false,
        };
        let (kept, undefined) = {
            let is_used = |symbol| self.is_used(context.semantic, symbol);
            let is_pure_expr = |expr| self.expr_is_pure(ast, context, expr);
            parameters::trailing_parameters(
                ast,
                Some(calls),
                context,
                &is_used,
                &is_pure_expr,
                trimmed_args,
                dropped_args,
                shorthand_values,
            )
        };
        parameters::apply_undefined(
            context,
            undefined,
            &mut parameters::InlinedOutput {
                values: &mut self.inlined,
                nodes: &mut self.inlined_set,
                order: &mut self.inlined_order,
                recheck_extents: context
                    .options
                    .dead_code
                    .then_some(&mut self.recheck_extents),
            },
        );
        kept
    }

    /// Removes references inside arguments dropped by `#1329` / `#1346`, skipping
    /// argument nodes already processed in an earlier iteration.
    pub(super) fn remove_dropped_arg_references(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        dropped_args: &[Expr],
        seen_dropped_args: &mut IdSet<NodeId>,
    ) -> DroppedEffects {
        let mut effects = DroppedEffects::default();
        let semantic = context.semantic;
        let mut finder = References {
            ast,
            semantic,
            found: Vec::new(),
        };
        for &arg in dropped_args {
            if seen_dropped_args.insert(arg.node_id()) {
                arg.visit_with(&mut finder);
            }
        }
        if finder.found.is_empty() {
            return effects;
        }
        let mut ready = std::mem::take(&mut self.ready);
        for id in finder.found {
            if self.is_removed(id) {
                continue;
            }
            if let Some(symbol) = semantic.reference(id).symbol {
                if !effects.affects_inline
                    && (self.inline_candidate_symbols.contains(symbol)
                        || self.record_candidate_symbols.contains(symbol)
                        || declarations.may_declare_function_or_alias(symbol))
                {
                    effects.affects_inline = true;
                }
                self.remove_reference(context, id, &mut ready);
                if !effects.param_became_unused
                    && semantic
                        .symbol_flags(symbol)
                        .contains(SymbolFlags::PARAMETER)
                    && !self.is_used(semantic, symbol)
                {
                    effects.param_became_unused = true;
                }
            } else {
                self.remove_reference(context, id, &mut ready);
            }
        }
        self.ready = ready;
        effects
    }

    /// Drops unused trailing side-effect-free arguments at proven local
    /// function call sites and IIFE call sites (`#1329`).
    #[expect(clippy::too_many_arguments)]
    pub(super) fn trim_call_arguments(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        state: &mut TrimState,
        moved_calls: &MovedCalls,
        trimmed_args: &mut FxHashMap<NodeId, parameters::TrimmedArgs>,
        dropped_args: &mut Vec<Expr>,
    ) {
        let semantic = context.semantic;
        let symbols = &declarations.param_symbols;
        let is_unused = |symbol| !self.is_used(semantic, symbol);
        let removed_changed = self.removed_count != state.last_removed_count;
        if !state.functions.is_empty() {
            if !state.scanned {
                for (function, limit) in state.functions.iter_mut().zip(&mut state.limits) {
                    if function.eligible == TrimEligible::No {
                        continue;
                    }
                    let params = function.params;
                    let needed = params.needed(symbols, function.needed as usize, is_unused);
                    function.needed = needed as u32;
                    *limit = if params.rest().flatten().is_some_and(|rest| !is_unused(rest)) {
                        TRIM_NO_LIMIT
                    } else {
                        needed as u32
                    };
                }
                state.collect_hot_calls(context, declarations, self);
                state.scanned = true;
            } else if removed_changed {
                let mut decreased = Vec::new();
                for (index, (function, limit)) in state
                    .functions
                    .iter_mut()
                    .zip(&mut state.limits)
                    .enumerate()
                {
                    if function.eligible == TrimEligible::No
                        || (function.needed == 0 && *limit == 0)
                    {
                        continue;
                    }
                    let old_limit = *limit;
                    let params = function.params;
                    let needed = params.needed(symbols, function.needed as usize, is_unused);
                    function.needed = needed as u32;
                    let new_limit = if params.rest().flatten().is_some_and(|rest| !is_unused(rest))
                    {
                        TRIM_NO_LIMIT
                    } else {
                        needed as u32
                    };
                    *limit = new_limit;
                    if new_limit < old_limit {
                        decreased.push((index, old_limit));
                    }
                }
                if !decreased.is_empty() {
                    state.collect_decreased_calls(context, declarations, self, &decreased);
                }
            }
            for &tc in &state.hot_calls {
                let index = tc.function as usize;
                let limit = state.limits[index];
                if tc.arg_len <= limit
                    || self.is_removed(tc.ref_id)
                    || self.removed_symbols.contains(tc.symbol)
                {
                    continue;
                }
                let function = &mut state.functions[index];
                if function.eligible == TrimEligible::Unknown {
                    function.eligible =
                        TrimState::eligible(context, declarations, function.params, index);
                }
                let needed = match function.eligible {
                    TrimEligible::Yes {
                        check_dynamic: false,
                    } => limit as usize,
                    TrimEligible::Yes {
                        check_dynamic: true,
                    } => {
                        let is_unused = |symbol| {
                            is_unused(symbol) && !context.dynamic.contains(semantic, symbol)
                        };
                        match function.params.max_needed_args(symbols, is_unused) {
                            Some(needed) => needed,
                            None => continue,
                        }
                    }
                    TrimEligible::No | TrimEligible::Unknown => {
                        state.limits[index] = TRIM_NO_LIMIT;
                        continue;
                    }
                };
                self.trim_single_call(ast, context, tc.call, needed, trimmed_args, dropped_args);
            }
        }
        // Also trim trailing pure arguments on IIFE calls (including moved ones).
        if !declarations.iife_calls.is_empty() {
            self.trim_iife_calls_cached(
                ast,
                context,
                declarations,
                state,
                removed_changed,
                trimmed_args,
                dropped_args,
            );
        }
        state.last_removed_count = self.removed_count;
        self.trim_moved_calls(
            ast,
            context,
            declarations,
            moved_calls,
            trimmed_args,
            dropped_args,
        );
    }

    /// Checks whether an IIFE is eligible for trailing-argument trimming,
    /// returning `Some(check_dynamic)` when eligible.
    #[inline]
    fn iife_check_dynamic(
        context: &Context<'_, '_>,
        function: NodeId,
        arrow: bool,
    ) -> Option<bool> {
        if !arrow && context.own_arguments.contains(function) {
            return None;
        }
        let dynamic = context.dynamic;
        if dynamic.is_empty() {
            return Some(false);
        }
        match context.semantic.scope_of(function) {
            Some(scope) => (!dynamic.is_visible(scope)).then_some(false),
            None => Some(true),
        }
    }

    /// The fewest leading arguments that a call of a function expression
    /// with `params` needs, or `None` when the call keeps all of them.
    fn iife_needed_args_with_dynamic(
        &self,
        context: &Context<'_, '_>,
        check_dynamic: bool,
        params: parameters::ParamList,
        symbols: &[u32],
    ) -> Option<usize> {
        let semantic = context.semantic;
        if check_dynamic {
            let dynamic = context.dynamic;
            params.max_needed_args(symbols, |symbol| {
                !dynamic.contains(semantic, symbol) && !self.is_used(semantic, symbol)
            })
        } else {
            params.max_needed_args(symbols, |symbol| !self.is_used(semantic, symbol))
        }
    }

    /// Drops unused trailing side-effect-free arguments of `declarations.iife_calls`
    /// using `state` to skip permanently ineligible and unchanged non-hot IIFEs
    /// across iterations.
    #[expect(clippy::too_many_arguments)]
    fn trim_iife_calls_cached(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        state: &mut TrimState,
        removed_changed: bool,
        trimmed_args: &mut FxHashMap<NodeId, parameters::TrimmedArgs>,
        dropped_args: &mut Vec<Expr>,
    ) {
        let semantic = context.semantic;
        let calls = &declarations.iife_calls;
        let symbols = &declarations.param_symbols;
        if !state.iife_scanned {
            for (index, iife) in calls.iter().enumerate() {
                let arg_len = iife.arguments as usize;
                if arg_len == 0 || iife.list.rest() == Some(None) {
                    continue;
                }
                let min_needed = iife
                    .list
                    .max_needed_args(symbols, |symbol| !self.is_used(semantic, symbol));
                if let Some(min_needed) = min_needed
                    && arg_len > min_needed
                {
                    let Some(check_dynamic) =
                        Self::iife_check_dynamic(context, iife.function, iife.arrow)
                    else {
                        continue;
                    };
                    let needed = if check_dynamic {
                        self.iife_needed_args_with_dynamic(context, true, iife.list, symbols)
                    } else {
                        Some(min_needed)
                    };
                    if let Some(needed) = needed
                        && arg_len > needed
                    {
                        state.hot_iifes.push((index as u32, check_dynamic));
                        self.trim_single_call(
                            ast,
                            context,
                            iife.call,
                            needed,
                            trimmed_args,
                            dropped_args,
                        );
                    } else {
                        state.pending_iifes.push(index as u32);
                    }
                } else {
                    // Opaque parameters (destructuring/defaults) never become unused.
                    let opaque_floor = iife.list.needed(symbols, iife.list.len(), |_| true);
                    if arg_len > opaque_floor {
                        state.pending_iifes.push(index as u32);
                    }
                }
            }
            state.iife_scanned = true;
            return;
        }
        if removed_changed && !state.pending_iifes.is_empty() {
            let hot_iifes = &mut state.hot_iifes;
            state.pending_iifes.retain(|&index| {
                let iife = &calls[index as usize];
                let arg_len = iife.arguments as usize;
                let min_needed = iife
                    .list
                    .max_needed_args(symbols, |symbol| !self.is_used(semantic, symbol));
                let Some(min_needed) = min_needed else {
                    return true;
                };
                if arg_len <= min_needed {
                    return true;
                }
                let Some(check_dynamic) =
                    Self::iife_check_dynamic(context, iife.function, iife.arrow)
                else {
                    return false;
                };
                if check_dynamic {
                    match self.iife_needed_args_with_dynamic(context, true, iife.list, symbols) {
                        Some(needed) if arg_len > needed => {
                            hot_iifes.push((index, true));
                            false
                        }
                        _ => true,
                    }
                } else {
                    hot_iifes.push((index, false));
                    false
                }
            });
        }
        for &(index, check_dynamic) in &state.hot_iifes {
            let iife = &calls[index as usize];
            if let Some(needed) =
                self.iife_needed_args_with_dynamic(context, check_dynamic, iife.list, symbols)
                && (iife.arguments as usize) > needed
            {
                self.trim_single_call(ast, context, iife.call, needed, trimmed_args, dropped_args);
            }
        }
    }

    /// Drops unused trailing side-effect-free arguments of `calls`, whose
    /// parameters are in `symbols`.
    fn trim_iifes(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        calls: &[parameters::Iife],
        symbols: &[u32],
        trimmed_args: &mut FxHashMap<NodeId, parameters::TrimmedArgs>,
        dropped_args: &mut Vec<Expr>,
    ) {
        let semantic = context.semantic;
        for iife in calls {
            let arg_len = iife.arguments as usize;
            if arg_len == 0 || iife.list.rest() == Some(None) {
                continue;
            }
            let Some(min_needed) = iife
                .list
                .max_needed_args(symbols, |symbol| !self.is_used(semantic, symbol))
            else {
                continue;
            };
            if arg_len <= min_needed {
                continue;
            }
            let Some(check_dynamic) = Self::iife_check_dynamic(context, iife.function, iife.arrow)
            else {
                continue;
            };
            let needed = if check_dynamic {
                let Some(needed) =
                    self.iife_needed_args_with_dynamic(context, true, iife.list, symbols)
                else {
                    continue;
                };
                if arg_len <= needed {
                    continue;
                }
                needed
            } else {
                min_needed
            };
            self.trim_single_call(ast, context, iife.call, needed, trimmed_args, dropped_args);
        }
    }

    /// Drops unused trailing side-effect-free arguments of the calls that
    /// functions move to.
    pub(super) fn trim_moved_calls(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        calls: &MovedCalls,
        trimmed_args: &mut FxHashMap<NodeId, parameters::TrimmedArgs>,
        dropped_args: &mut Vec<Expr>,
    ) {
        self.trim_iifes(
            ast,
            context,
            &calls.declared,
            &declarations.param_symbols,
            trimmed_args,
            dropped_args,
        );
        self.trim_iifes(
            ast,
            context,
            &calls.exprs,
            &calls.symbols,
            trimmed_args,
            dropped_args,
        );
    }

    fn trim_single_call(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        call: CallExpression,
        needed: usize,
        trimmed_args: &mut FxHashMap<NodeId, parameters::TrimmedArgs>,
        dropped_args: &mut Vec<Expr>,
    ) {
        if !self.can_trim_call(ast, context, call) || !can_trim_arguments(ast, call, needed) {
            return;
        }
        let arguments = call.arguments(ast);
        let arg_len = arguments.len();
        let mut kept_len = arg_len;
        while kept_len > needed {
            let ArgumentData::Expr(arg) =
                ast.argument_data(arguments.get_node(ast, kept_len - 1).unwrap())
            else {
                break;
            };
            if !self.expr_is_pure(ast, context, arg) {
                break;
            }
            dropped_args.push(arg);
            kept_len -= 1;
        }
        if kept_len < arg_len {
            record_trimmed_len(trimmed_args, call.node_id(), kept_len);
        }
    }

    fn can_trim_call(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        call: CallExpression,
    ) -> bool {
        let call_node = call.node_id();
        !(call.optional(ast)
            || context.dropped_calls.contains(call_node)
            || !self.wrapper_calls.is_empty() && self.wrapper_calls.contains_key(&call_node))
    }

    /// Even when a shadow prevents moving the function, exposing a direct
    /// call through collapse can drop trailing arguments on the next pass.
    pub(super) fn direct_call_trim(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        init: NodeId,
        call: CallExpression,
    ) -> Option<AliasTrim> {
        let semantic = context.semantic;
        let index = semantic
            .reference_of(init)
            .and_then(|id| semantic.reference(id).symbol)
            .and_then(|symbol| declarations.function_index(symbol))?;
        let params = declarations.function_list[index].2;
        let TrimEligible::Yes { check_dynamic } =
            TrimState::eligible(context, declarations, params, index)
        else {
            return None;
        };
        let needed = params.max_needed_args(&declarations.param_symbols, |symbol| {
            !self.is_used(semantic, symbol)
                && !(check_dynamic && context.dynamic.contains(semantic, symbol))
        })?;
        if !self.can_trim_call(ast, context, call)
            || (call.arguments(ast).len() <= needed && !has_spread(ast, call.arguments(ast)))
        {
            return None;
        }

        // Folding and spread expansion can change the last argument. Save
        // the read facts the traversal needs to test its final expression.
        let args = call.arguments(ast);
        let mut finder = References {
            ast,
            semantic,
            found: Vec::new(),
        };
        for id in args.iter().rev() {
            let arg = ast.get_node_in_sub_range(id);
            arg.visit_with(&mut finder);
            if matches!(ast.argument_data(arg), ArgumentData::Expr(_)) {
                break;
            }
        }
        let mut reads = finder
            .found
            .into_iter()
            .map(|id| semantic.reference(id).node)
            .filter(|&node| self.is_pure_read(ast, context, node))
            .collect::<Vec<_>>();
        reads.sort_unstable();
        Some(AliasTrim {
            needed,
            pure_reads: reads.into_boxed_slice(),
        })
    }

    /// Whether `expr` is side-effect-free under current analysis state.
    pub(super) fn expr_is_pure(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        expr: Expr,
    ) -> bool {
        let unwrapped = skip_parentheses(ast, expr);
        match ast.expr_data(unwrapped) {
            ExprData::CallExpression(call) => {
                if context.dropped_calls.contains(call.node_id()) {
                    return true;
                }
                if !self.wrapper_calls.is_empty()
                    && self.wrapper_calls.contains_key(&call.node_id())
                {
                    return call.arguments(ast).iter().all(|id| {
                        matches!(
                            ast.argument_data(ast.get_node_in_sub_range(id)),
                            ArgumentData::Expr(arg) if self.expr_is_pure(ast, context, arg)
                        )
                    });
                }
            }
            ExprData::ChainExpression(_) if context.dropped_calls.contains(unwrapped.node_id()) => {
                return true;
            }
            ExprData::ConditionalExpression(conditional)
                if self.branches_set.contains(conditional.node_id())
                    && let Some(&keep_first) = self.branches.get(&conditional.node_id()) =>
            {
                let kept = if keep_first {
                    conditional.consequent(ast)
                } else {
                    conditional.alternate(ast)
                };
                return self.expr_is_pure(ast, context, conditional.test(ast))
                    && self.expr_is_pure(ast, context, kept);
            }
            ExprData::LogicalExpression(logical)
                if self.branches_set.contains(logical.node_id())
                    && let Some(&keep_first) = self.branches.get(&logical.node_id()) =>
            {
                return self.expr_is_pure(ast, context, logical.left(ast))
                    && (keep_first || self.expr_is_pure(ast, context, logical.right(ast)));
            }
            _ => {}
        }
        let pure = |node: NodeId| self.is_pure_read(ast, context, node);
        !may_have_side_effects_with(ast, unwrapped, &pure)
    }

    pub(super) fn is_pure_read(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        node: NodeId,
    ) -> bool {
        if context.globals_filter.contains(node)
            || self.inlined_set.contains(node)
            || self.initialized_function_reads.contains(node)
        {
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
        if !reference.flags.is_read_only() {
            return false;
        }
        let flags = semantic.symbol_flags(symbol);
        if flags.contains(SymbolFlags::FUNCTION_EXPRESSION) {
            return false;
        }
        let has_param_or_catch = flags.intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR);
        if context.in_function.contains(symbol)
            && flags.intersects(
                SymbolFlags::FUNCTION_SCOPED_VAR
                    | SymbolFlags::PARAMETER
                    | SymbolFlags::FUNCTION
                    | SymbolFlags::CATCH_VAR,
            )
            && (!has_param_or_catch
                || semantic.declarations(symbol).all(|declaration| {
                    !declaration
                        .flags
                        .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
                        || parameters_end(ast, semantic, context.order, declaration.scope)
                            .is_some_and(|end| end == 0 || context.order.start(node) >= end)
                }))
        {
            return true;
        }
        if !context.dynamic.is_empty() && context.dynamic.contains(semantic, symbol) {
            return false;
        }
        is_initialized(flags)
            && !semantic.declarations(symbol).any(|declaration| {
                crate::compress::is_global_var(
                    semantic.scope(declaration.scope).kind,
                    declaration.flags,
                ) || declaration
                    .flags
                    .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
                    && parameters_end(ast, semantic, context.order, declaration.scope)
                        .is_none_or(|end| end != 0 && context.order.start(node) < end)
            })
    }
}

pub(super) fn record_trimmed_len(
    trimmed_args: &mut FxHashMap<NodeId, parameters::TrimmedArgs>,
    call_node: NodeId,
    kept_len: usize,
) {
    let mask_limit = if kept_len < 64 {
        (1u64 << kept_len) - 1
    } else {
        u64::MAX
    };
    trimmed_args
        .entry(call_node)
        .and_modify(|existing| {
            existing.len = existing.len.min(kept_len);
            existing.dropped_mask &= mask_limit;
        })
        .or_insert(parameters::TrimmedArgs {
            len: kept_len,
            dropped_mask: 0,
        });
}

pub(super) fn merge_trimmed_args(
    trimmed_args: &mut FxHashMap<NodeId, parameters::TrimmedArgs>,
    prelim: FxHashMap<NodeId, parameters::TrimmedArgs>,
) {
    for (call_node, entry) in prelim {
        record_trimmed_len(trimmed_args, call_node, entry.len);
    }
}

fn can_trim_arguments(ast: &Ast<'_>, call: CallExpression, needed: usize) -> bool {
    let arguments = call.arguments(ast);
    let arg_len = arguments.len();
    if arg_len <= needed {
        return false;
    }
    // A spread before `needed` can expand to zero elements and shift
    // later arguments left into needed parameter slots.
    for index in 0..needed {
        if matches!(
            ast.argument_data(arguments.get_node(ast, index).unwrap()),
            ArgumentData::SpreadElement(_)
        ) {
            return false;
        }
    }
    true
}

/// Facts needed to check a direct call after argument rewrites.
pub(in crate::compress) struct AliasTrim {
    needed: usize,
    pure_reads: Box<[NodeId]>,
}

impl AliasTrim {
    pub(in crate::compress) fn would_trim(
        &self,
        ast: &Ast<'_>,
        call: CallExpression,
        flags: &crate::node_flags::NodeFlags,
    ) -> bool {
        if !can_trim_arguments(ast, call, self.needed) {
            return false;
        }
        let args = call.arguments(ast);
        let ArgumentData::Expr(arg) =
            ast.argument_data(args.get_node(ast, args.len() - 1).unwrap())
        else {
            return false;
        };
        !may_have_side_effects_with(ast, arg, &|node| {
            flags.is_pure_read(node) || self.pure_reads.binary_search(&node).is_ok()
        })
    }
}
