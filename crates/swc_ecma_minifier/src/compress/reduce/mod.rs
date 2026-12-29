//! Fixed-point analysis for unused declaration removal (`unused`) and constant
//! inlining (`reduce_vars`).
//!
//! Iterates live use counts before traversal so chains of unused declarations
//! and never-reassigned local constants are eliminated in a single pass.
//!
//! ```js
//! // Before
//! function f() {
//!   const a = 1;
//!   const unused = a + 2;
//!   return a + 3;
//! }
//!
//! // After
//! function f() {
//!   return 4;
//! }
//! ```

mod alias;
mod collapse;
mod dead_code;
mod declarations;
mod eval;
mod groups;
mod inline;
mod pure_calls;
mod records;
mod scan;
mod trim;
mod unused;
mod wrappers;

use std::cell::RefCell;

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Ast, AstWtf8, BinaryOperator, CallExpression, ExportSpecifier, Expr, ExprData,
    FormalParameters, IdentifierReference, JsxIdentifier, NodeId, NodeKind, NodeKindData, ScopeId,
    SymbolId, VariableKind, Visit, VisitWith,
};
use swc_next_ecma_semantic::{ReferenceId, Semantic, SymbolFlags, scope::ScopeKind};

pub(super) use self::{
    alias::{AliasedRead, apply_aliases},
    declarations::{Declarations, Declarator, FunctionLikeDecl, StatementListInfo},
    eval::keeps_left,
    inline::reads_follow,
    unused::keeps_class,
    wrappers::{WrapperArgument, WrapperBody},
};
use self::{
    declarations::{DECL_EMPTY, Write},
    eval::ConstantCallsState,
    groups::{GroupSearch, is_function_or_class},
    inline::{DormantWrittenInline, InlineCandidate},
    records::RecordCandidate,
    trim::{MovedCalls, PrelimIife, PrelimIifeData, TrimState, merge_trimmed_args},
    unused::{NO_REFS_EXTENT, RemovableKind, UnusedState, dropped_parts, removable_kind},
    wrappers::WrapperCandidate,
};
use super::{
    ScopeInfo,
    inline::{MoveDecisionState, MovedFunctions},
    order::{Extent, TreeOrder},
    parameters,
    value::Value,
};
use crate::{
    CompressOptions,
    dynamic::DynamicScopes,
    id_set::{IdSet, SmallNodeSet},
    mangle::Renames,
    node_flags::NodeFlags,
};

/// A constant that replaces the reads of an inlined binding.
#[derive(Clone, Copy)]
pub(super) enum Constant {
    Undefined,
    Null,
    Boolean(bool),
    Number(f64),
    String(AstWtf8),
}

impl Constant {
    pub(super) fn value<'a>(self, ast: &Ast<'a>) -> Value<'a> {
        match self {
            Self::Undefined => Value::Undefined,
            Self::Null => Value::Null,
            Self::Boolean(value) => Value::Boolean(value),
            Self::Number(value) => Value::Number(value),
            Self::String(value) => Value::String(ast.get_wtf8(value)),
        }
    }
}

type ReducedReturns = FxHashMap<NodeId, (FormalParameters, Option<Expr>)>;

#[derive(Default)]
pub(super) struct Reduction {
    /// The parameters that each function keeps, by function node.
    pub(super) parameters: FxHashMap<NodeId, parameters::Kept>,
    /// The arguments that each call keeps after dropping unused trailing pure
    /// arguments and middle IIFE arguments, by call node.
    pub(super) trimmed_args: FxHashMap<NodeId, parameters::TrimmedArgs>,
    /// Direct calls to trivial local wrapper functions to inline,
    /// by call node.
    pub(super) wrapper_calls: FxHashMap<NodeId, WrapperBody>,
    /// The arguments that wrapper calls keep when trailing arguments were
    /// dropped before the wrapper was accepted, by call node. They are
    /// merged into `trimmed_args` at the end, because the later trimming
    /// rounds skip wrapper calls.
    wrapper_trimmed_args: FxHashMap<NodeId, parameters::TrimmedArgs>,
    /// Wrappers that can still become eligible for inlining.
    wrapper_candidates: Vec<WrapperCandidate>,
    /// Lazily populated map from callee reference node to its `CallExpression`,
    /// restricted to wrapper candidates' callee uses.
    wrapper_callee_calls: FxHashMap<NodeId, CallExpression>,
    /// Whether `wrapper_callee_calls` has been populated for the surviving
    /// wrapper candidates.
    wrapper_callee_calls_built: bool,
    /// Bindings whose declarations the traversal removes.
    pub(super) removed: IdSet<NodeId>,
    /// Names of the removed function declarations.
    pub(super) functions: IdSet<NodeId>,
    /// Lazily computed call-constant index (eligible local function
    /// declarations and `CallExpression` nodes that may fold to constants).
    constant_calls: RefCell<ConstantCallsState>,
    /// Functions reduced to a single return. A bare return gives `undefined`.
    /// Allocated lazily only when a branch or unreachable-code decision
    /// exposes a return.
    reduced_returns: Option<Box<ReducedReturns>>,
    /// Whether `inline()` has run at least once (so dropped inline candidates
    /// may need re-collection when a return later resolves).
    inline_ran: bool,
    /// Names of the removed class declarations. The traversal keeps their
    /// heritage.
    pub(super) classes: IdSet<NodeId>,
    /// Bindings without uses outside removed code whose initializers can
    /// have side effects. The traversal replaces their declarators with
    /// the side effects; see `Compressor::extract_unused`.
    pub(super) extracted: IdSet<NodeId>,
    /// Symbols of a kind whose declarations can be removed when they lose
    /// their uses. The kind does not depend on where the declaration is, so
    /// moving it does not change how a repeated pass treats its reads.
    pub(super) removable: IdSet<SymbolId>,
    /// The constant that replaces each read of an inlined binding.
    pub(super) inlined: FxHashMap<NodeId, Constant>,
    /// The nodes in `inlined`, in the order they were added, so that the
    /// group search checks only the declarations around new ones.
    inlined_order: Vec<NodeId>,
    /// Keys of `inlined`, tested before hashing during constant evaluation.
    pub(super) inlined_set: IdSet<NodeId>,
    /// Whether `inlined` contains any `MemberExpression` nodes (from constant
    /// record propagation).
    pub(super) has_inlined_members: bool,
    /// `MemberExpression` nodes present in `context.globals`, stored compactly
    /// to avoid probing the full-AST `NodeFlags` array on every member access.
    global_members: SmallNodeSet,
    /// Removed bindings whose initializers are constants written with reads,
    /// such as `a + 1` for an inlined `a`, or are in skipped code. The
    /// traversal removes them before it folds the initializers.
    pub(super) constant_bindings: IdSet<NodeId>,
    /// The only read of each binding whose declarator `collapse_vars` can
    /// move into the read, by binding.
    pub(super) collapse_reads: FxHashMap<NodeId, NodeId>,
    /// The two reads of each binding whose declarator `collapse_vars` can
    /// move into the first read once the traversal removed the second, by
    /// binding. The second read can be the repeated read in `a ? a : b`,
    /// which the conditionals rewrite removes; see `booleans::read_branch`.
    pub(super) collapse_pairs: FxHashMap<NodeId, (NodeId, NodeId)>,
    /// The reads of each binding initialized with an object literal whose
    /// declarator `collapse_vars` can move into the last remaining read once
    /// the traversal removed the others, by binding. The removed reads are
    /// the objects of property assignments that the statement-list rewrite
    /// moves into the literal; see `statements::join_object_assignments`.
    pub(super) collapse_groups: FxHashMap<NodeId, Box<[NodeId]>>,
    /// Uninitialized local `var`/`let` bindings with one live read and only
    /// plain assignments, whose final assignment and declarator can drop
    /// together once conditional hoisting merges all writes into one.
    pub(super) single_writes: super::collapse::SingleWrites,
    /// Reads in functions and classes that would let `collapse_vars` move
    /// a value into them if they were not nested, paired with the enclosing
    /// execution container of their declaration. A call that becomes the
    /// value of its function must keep such a read nested relative to that
    /// container, so `inline` keeps calls that would lift it out; see `iife`.
    pub(super) nested_collapse_reads: Vec<(NodeId, Option<NodeId>)>,
    /// Assignments that the traversal replaces with their right-hand sides.
    pub(super) dropped_writes: IdSet<NodeId>,
    /// Reads in the unused values of removed writes, which the traversal
    /// drops as reads without side effects.
    pub(super) dropped_reads: IdSet<NodeId>,
    /// Eliminated alias reads to rename to their target's printed name.
    pub(super) alias_reads: Vec<alias::AliasedRead>,
    /// Target symbols that had at least one alias redirected to them.
    pub(super) alias_targets: IdSet<SymbolId>,
    /// Redirected reads per alias target symbol.
    pub(super) alias_target_reads: FxHashMap<SymbolId, Vec<ReferenceId>>,
    /// Initializer references removed with eliminated alias declarators.
    pub(super) alias_removed_refs: IdSet<ReferenceId>,
    /// Reads of eliminated `this` aliases (`var self = this`) that become
    /// `this`.
    pub(super) this_reads: Vec<NodeId>,
    /// Reads of lexical function bindings that cannot run before initialization.
    initialized_function_reads: IdSet<NodeId>,
    /// Lazily computed initialization end position of local functions that
    /// only return values without side effects, indexed by `SymbolId`; see
    /// `is_pure_call`.
    pure_callees: RefCell<Vec<u32>>,
    /// Bindings with writes that can go away with their declarations.
    write_only: IdSet<SymbolId>,
    /// Assignments by target reference, including the receiver of a dead property write.
    writes: FxHashMap<NodeId, Write>,
    pub(super) removed_symbols: IdSet<SymbolId>,
    inlined_symbols: IdSet<SymbolId>,
    /// Lazy unused-declaration state per symbol, indexed by `SymbolId`.
    /// Empty before `remove_unused` first runs.
    unused_states: Vec<UnusedState>,
    /// Removable declarations that can be removed or extracted, with the
    /// maximum extent whose references their removal drops. Drained on the
    /// first `remove_unused` call to initialize `unused_states`.
    trackable: Vec<(SymbolId, Extent)>,
    /// The number of uses of each symbol outside removed code, by symbol.
    /// Empty until a reference is in removed code.
    live_uses: Vec<u32>,
    /// Whether each reference is in removed code.
    removed_references: IdSet<ReferenceId>,
    /// Number of references in removed code.
    removed_count: usize,
    /// Symbols that lost a use since `update_moved` last ran, or `None`
    /// when any symbol may have lost one.
    lost_uses: Option<IdSet<SymbolId>>,
    /// Trackable symbols with no live uses outside their declaration extent
    /// whose containers are not ready yet (e.g. initializers that may become
    /// constant, or declarators with side effects kept for `extracted`).
    pending: Vec<SymbolId>,
    /// Snapshot of `(inlined.len(), dead_revision, moved.candidates_len())`
    /// when `pending` was last checked, to skip redundant re-scans when
    /// nothing that affects `container()` / `effects_container()` changed.
    pending_checked: Option<(usize, u32, usize)>,
    /// The trackable declarations that `queue_unused_groups` can remove
    /// together, in tree order, with whether the search starts from them:
    /// function and class declarations, and declarators of functions and
    /// classes. Other declarators with references join the search when they
    /// cover a use of a declaration in it.
    group_members: Vec<(SymbolId, Extent, bool)>,
    /// The state of the group search after `queue_unused_groups` last ran.
    groups: Option<Box<GroupSearch>>,
    /// The declarations in `UnusedState::Lazy` that lost a use outside their
    /// extents since `queue_unused_groups` last ran.
    groups_lost: Vec<SymbolId>,
    /// Symbols whose live outside uses reached zero outside `remove_unused`.
    ready: Vec<SymbolId>,
    /// Bindings that may be inlined, in tree order.
    inline_candidates: Vec<InlineCandidate>,
    /// Symbols in `inline_candidates`.
    inline_candidate_symbols: IdSet<SymbolId>,
    /// Resolved reference nodes of symbols in `inline_candidates`, tested in
    /// `decide_branches` without touching `Semantic`.
    inline_candidate_reads: IdSet<NodeId>,
    /// Whether `inline_candidates` is non-empty.
    has_inline_candidates: bool,
    /// Local constant object-literal bindings whose non-escaping property reads
    /// may be propagated.
    record_candidates: Vec<RecordCandidate>,
    /// Symbols in `record_candidates`.
    record_candidate_symbols: IdSet<SymbolId>,
    /// Resolved `IdentifierReference` nodes of symbols in `record_candidates`,
    /// populated lazily only when `record_candidates` is non-empty.
    record_candidate_reads: IdSet<NodeId>,
    /// Whether `record_candidates` is non-empty (remains true while
    /// `record_candidates` is taken during `inline_records`).
    has_record_candidates: bool,
    /// Inline candidates with a non-read-only use, parked lazily out of
    /// `inline_candidates` until all their non-read-only uses are removed.
    dormant_written: Option<Box<DormantWrittenInline>>,
    /// Reads that an equality comparison with a constant holds, as `a` in
    /// `a === "b"`, with the operator and the constant. Inlining a constant
    /// that folds the comparison there costs nothing; see `inline`.
    compared_reads: FxHashMap<NodeId, (BinaryOperator, Expr)>,
    /// Whether `compared_reads` has been lazily computed.
    compared_reads_computed: bool,
    /// Single-use functions that move to their use.
    pub(super) moved: MovedFunctions,
    /// Branches whose tests are constant, by the node of the `if`, `while`,
    /// or `for` statement, or the conditional or logical expression, with
    /// whether the traversal keeps the first branch: the consequent, the
    /// loop body, or the left operand.
    pub(super) branches: FxHashMap<NodeId, bool>,
    /// Keys of `branches`, tested before hashing in `always_jumps` and rechecks.
    branches_set: IdSet<NodeId>,
    /// The `if` statements and conditional expressions in `branches` whose
    /// tests have side effects that the traversal keeps, as in
    /// `if (a() && false)`.
    pub(super) kept_tests: IdSet<NodeId>,
    /// Statements that follow a `return`, `throw`, `break`, or `continue`
    /// in their list, which the traversal removes; see
    /// `remove_unreachable`.
    pub(super) unreachable: IdSet<NodeId>,
    /// Pre-order start positions of decided `if` branches in `branches`;
    /// `always_jumps` only reads `IfStatement` entries.
    decided_if_starts: Vec<u32>,
    /// Number of decided `if` branches when statement lists were last checked for jumps.
    unreachable_branches: Option<usize>,
    /// The `if` statements whose tests never become constant.
    kept_ifs: IdSet<NodeId>,
    /// Whether an undecided test calls a function with an undecided `if`
    /// statement, so deciding that statement can decide the test.
    awaits_returns: bool,
    /// Whether a pending test has a known truthiness; see `settles_tests`.
    awaits_value: bool,
    /// Whether nothing more is inlined, so the tests whose values could still
    /// become constant are decided from their truthiness.
    settles_tests: bool,
    /// Branches whose tests are not constant yet, with their pre-order start positions.
    pending_branches: Vec<(NodeId, u32)>,
    /// The branches in `kept_tests`, with their pre-order start positions.
    /// Inlining can still make their tests removable; see `release_tests`.
    kept_branches: Vec<(NodeId, u32)>,
    /// Function extents whose trailing parameters were newly inlined, requiring
    /// branches inside them to be rechecked.
    recheck_extents: Vec<Extent>,
    /// The statements and expressions in code that the decided branches
    /// skip, and the declarators in it.
    dead: IdSet<NodeId>,
    /// Incremented whenever `remove_dead` marks skipped code.
    dead_revision: u32,
    /// Incremented whenever `remove_dead` marks a skipped statement.
    dead_statements: u32,
    /// The skipped expressions that `remove_dead` marked, in order, so that
    /// the group search checks only the declarations around and in them.
    dead_expressions: Vec<NodeId>,
    /// Counts of inlined reads and single-use move candidates when branches
    /// were last decided. A newly resolved return also forces a recheck.
    decided_with: Option<(usize, usize)>,
}

/// Fast membership filter for `Context::globals` during `Reduction::build`.
///
/// Most files have only a handful of global constant replacements (e.g.
/// `undefined`, `Infinity`, `NaN`), so a small contiguous list stays in a
/// single L1 cache line instead of streaming through the full-AST `NodeFlags`
/// array on every expression evaluation.
pub(super) enum GlobalsFilter<'a> {
    Empty,
    /// The ids, and a mask with bit `id % 64` for each, which rejects most
    /// other ids without a search.
    Small(u64, Vec<NodeId>),
    Flags(&'a NodeFlags),
}

impl<'a> GlobalsFilter<'a> {
    pub(super) fn new(globals: &FxHashMap<NodeId, Constant>, flags: &'a NodeFlags) -> Self {
        if globals.is_empty() {
            Self::Empty
        } else if globals.len() <= 32 {
            let ids: Vec<NodeId> = globals.keys().copied().collect();
            let mask = ids.iter().fold(0, |mask, &id| mask | Self::bit(id));
            Self::Small(mask, ids)
        } else {
            Self::Flags(flags)
        }
    }

    #[inline(always)]
    fn bit(id: NodeId) -> u64 {
        1 << (id.index() % 64)
    }

    #[inline(always)]
    pub(super) fn contains(&self, id: NodeId) -> bool {
        match self {
            Self::Empty => false,
            Self::Small(mask, ids) => mask & Self::bit(id) != 0 && ids.contains(&id),
            Self::Flags(flags) => flags.is_replaced(id),
        }
    }
}

pub(super) struct Context<'s, 'a> {
    pub(super) semantic: &'s Semantic<'a>,
    pub(super) options: &'s CompressOptions,
    /// Symbols that only local code can see: those declared inside a
    /// function, and with `top_level`, top-level symbols that are not
    /// exported.
    pub(super) in_function: &'s IdSet<SymbolId>,
    /// `const` symbols that other code can see: top-level ones without
    /// `top_level`, and exported ones. Reads take their value, and the
    /// declarations stay.
    pub(super) exposed_consts: &'s [SymbolId],
    /// Constants of global reads and property chains.
    pub(super) globals: &'s FxHashMap<NodeId, Constant>,
    /// Fast filter for keys of `globals`, tested before hashing during constant evaluation.
    pub(super) globals_filter: GlobalsFilter<'s>,
    /// The printed length of each binding's name.
    pub(super) name_length: &'s dyn Fn(&Ast<'_>, NodeId) -> usize,
    /// The names that mangling gives.
    pub(super) renames: &'s Renames,
    /// Code that the traversal removes regardless of declarations, such as
    /// the calls that `drop_console` removes.
    pub(super) removed_code: &'s [NodeId],
    /// Calls that the traversal replaces with `undefined`.
    pub(super) dropped_calls: &'s IdSet<NodeId>,
    /// Scopes that dynamic lookup can see.
    pub(super) dynamic: &'s DynamicScopes,
    /// Functions whose own `arguments` object is referenced.
    pub(super) own_arguments: &'s IdSet<NodeId>,
    /// The positions of the nodes in the tree, which the analysis compares
    /// in place of source spans.
    pub(super) order: &'s TreeOrder,
    /// Symbols with a use that does not only read them, such as a write.
    pub(super) not_read_only: &'s IdSet<SymbolId>,
    /// Precomputed per-scope metadata for O(1) boundary and function queries.
    pub(super) scopes: &'s ScopeInfo,
    /// Per-node flags populated before reduction (including `complex_params`).
    pub(super) flags: &'s NodeFlags,
    /// Reads of global collection constructors, whose empty constructions
    /// the traversal drops; see `Candidates::collections`.
    pub(super) collections: &'s IdSet<NodeId>,
    /// Reads of unmodified global namespaces; see `Collapse::namespaces`.
    pub(super) namespaces: &'s IdSet<NodeId>,
}

impl Reduction {
    pub(super) fn build<'s, 'a>(
        ast: &mut Ast<'a>,
        context: &Context<'s, 'a>,
        declarations: &mut Declarations,
    ) -> Self {
        let mut reduction = Self::default();
        let options = context.options;
        if !options.unused
            && !options.reduce_vars
            && !options.collapse_vars
            && !options.reduce_funcs
            && !options.dead_code
            && !options.inline
            && !options.side_effects
            && !options.iife_params
        {
            let mut dropped_args = Vec::new();
            let mut shorthand_values = None;
            let (kept, undefined) = parameters::trailing_parameters(
                ast,
                None,
                context,
                &|symbol| !context.semantic.uses(symbol).is_empty(),
                &|_| false,
                &mut reduction.trimmed_args,
                &mut dropped_args,
                &mut shorthand_values,
            );
            reduction.parameters = kept;
            parameters::apply_undefined(
                context,
                undefined,
                &mut parameters::InlinedOutput {
                    values: &mut reduction.inlined,
                    nodes: &mut reduction.inlined_set,
                    order: &mut reduction.inlined_order,
                    recheck_extents: None,
                },
            );
            return reduction;
        }
        if !context.globals.is_empty() {
            for &node in context.globals.keys() {
                if ast.node_kind(node) == NodeKind::MemberExpression {
                    reduction.global_members.insert(node);
                }
            }
        }
        if options.reduce_funcs {
            reduction.moved = MovedFunctions::collect(ast, context, declarations);
            if reduction.moved.has_pending() {
                reduction.lost_uses = Some(IdSet::default());
            }
        }
        if options.unused {
            let symbol_count = context.semantic.symbol_count();
            if symbol_count >= 64 {
                reduction.removable = IdSet::with_capacity(symbol_count);
            }
            let trackable_cap = (declarations.declarator_list.len()
                + declarations.function_list.len()
                + declarations.class_list.len())
            .min(symbol_count);
            if trackable_cap > 0 {
                reduction.trackable.reserve(trackable_cap);
            }
            let check_write_only = !options.keep_fn_names
                && !options.keep_class_names
                && !declarations.writes.is_empty();
            let mut write_only_candidates = IdSet::default();
            let symbol_decls = &declarations.symbol_decls;
            for symbol in context.in_function.iter() {
                let raw = symbol_decls
                    .get(symbol.index())
                    .copied()
                    .unwrap_or(DECL_EMPTY);
                if raw == DECL_EMPTY {
                    continue;
                }
                let Some(kind) = removable_kind(ast, context, declarations, symbol, raw) else {
                    continue;
                };
                reduction.removable.insert(symbol);
                match kind {
                    RemovableKind::Trackable { extent } => {
                        reduction.trackable.push((symbol, extent));
                        reduction.group_members.push((symbol, extent, true));
                    }
                    RemovableKind::TrackableVar {
                        declaration,
                        declarator,
                    } => {
                        let extent = if init_has_no_references(ast, declarator.init) {
                            NO_REFS_EXTENT
                        } else {
                            declarator.extent
                        };
                        reduction.trackable.push((symbol, extent));
                        let searched = is_function_or_class(ast, declarator.init);
                        if searched || extent.end != 0 {
                            reduction.group_members.push((symbol, extent, searched));
                        }
                        if check_write_only
                            && matches!(declarator.kind, VariableKind::Var | VariableKind::Let)
                        {
                            write_only_candidates.insert(symbol);
                        }
                        if options.reduce_vars {
                            reduction.try_push_inline_candidate(
                                ast,
                                context,
                                declarations,
                                symbol,
                                declaration,
                                declarator,
                            );
                        }
                    }
                    RemovableKind::LoopHead => {}
                }
            }
            crate::compress::sort_by_u32_key(&mut reduction.group_members, |&(_, extent, _)| {
                extent.start
            });
            reduction.collect_initialized_function_reads(ast, context, declarations);
            if check_write_only {
                reduction.collect_write_only(context, &write_only_candidates, &declarations.writes);
            }
            if options.pristine_globals && !declarations.property_writes.is_empty() {
                reduction.collect_property_writes(ast, context, declarations);
            }
            if options.reduce_vars {
                reduction.collect_exposed_const_candidates(ast, context, declarations);
                reduction.finish_inline_candidates(ast, context, declarations);
            }
        } else if options.reduce_vars {
            reduction.collect_inline_candidates(ast, context, declarations);
        }
        // The reads in removed code are not uses. The references are found
        // in the nodes, because a generated call can have the span of other
        // code.
        let mut ready = Vec::new();
        for &node in context.removed_code {
            let mut finder = References {
                ast,
                semantic: context.semantic,
                found: Vec::new(),
            };
            match ast.kind_data(node) {
                NodeKindData::IdentifierReference(read) => read.visit_with(&mut finder),
                NodeKindData::CallExpression(call) => call.visit_with(&mut finder),
                NodeKindData::ChainExpression(chain) => chain.visit_with(&mut finder),
                _ => {}
            }
            for id in finder.found {
                reduction.remove_reference(context, id, &mut ready);
            }
        }
        // The traversal keeps only the arguments of unused annotated calls.
        if options.side_effects {
            for &call in &declarations.unused_calls {
                let mut finder = References {
                    ast,
                    semantic: context.semantic,
                    found: Vec::new(),
                };
                let mut reads = Vec::new();
                let pure = |node| reduction.pure_local_read(ast, context, node);
                dropped_parts(ast, call, context.options, &mut finder, &pure, &mut reads);
                for read in reads {
                    reduction.dropped_reads.insert(read);
                }
                for id in finder.found {
                    reduction.remove_reference(context, id, &mut ready);
                }
            }
        }
        reduction.ready = ready;
        reduction.reduce(ast, context, declarations);
        if options.inline {
            reduction.collect_wrapper_candidates(ast, context, declarations);
        }
        let mut returns_scanned = reduction.reduced_returns_len();
        let mut trim_state = options.side_effects.then(|| TrimState::new(declarations));
        // Inline trivial local wrappers and drop unused pure
        // arguments before deciding single-use moves so newly unused or
        // single-use declarations are handled in the same pass.
        let mut shorthand_values: Option<IdSet<NodeId>> = None;
        let mut move_state: Option<Box<MoveDecisionState<'s>>> = None;
        let mut seen_dropped_args = IdSet::default();
        let (mut prelim_trimmed, mut prelim_iife) = loop {
            let before = reduction.removed_count;
            if options.inline && returns_scanned < reduction.reduced_returns_len() {
                returns_scanned = reduction.reduced_returns_len();
                reduction.recollect_wrapper_candidates(ast, context, declarations);
            }
            let inlined_wrappers = options.inline
                && !reduction.wrapper_candidates.is_empty()
                && reduction.inline_wrappers(ast, context, declarations, &seen_dropped_args, false);
            let mut dropped_args = Vec::new();
            let mut iife_result = PrelimIife::None;
            if options.iife_params && !declarations.iife_calls.is_empty() {
                let mut iife_trimmed = FxHashMap::default();
                let (kept, undefined) = parameters::trailing_parameters(
                    ast,
                    Some(parameters::Calls {
                        iife: &declarations.iife_calls,
                        moved_declared: &[],
                        symbols: &declarations.param_symbols,
                        moved: &[],
                        moved_symbols: &[],
                        iife_only: true,
                    }),
                    context,
                    &|symbol| reduction.is_used(context.semantic, symbol),
                    &|expr| reduction.expr_is_pure(ast, context, expr),
                    &mut iife_trimmed,
                    &mut dropped_args,
                    &mut shorthand_values,
                );
                if options.keep_fargs {
                    iife_result =
                        if kept.is_empty() && undefined.is_empty() && iife_trimmed.is_empty() {
                            PrelimIife::Empty
                        } else {
                            PrelimIife::NonEmpty(Box::new(PrelimIifeData {
                                kept,
                                undefined,
                                trimmed_args: iife_trimmed,
                            }))
                        };
                }
            }
            let mut call_trimmed = FxHashMap::default();
            if let Some(state) = trim_state.as_mut() {
                reduction.trim_call_arguments(
                    ast,
                    context,
                    declarations,
                    state,
                    &MovedCalls::default(),
                    &mut call_trimmed,
                    &mut dropped_args,
                );
            }
            let mut dropped_affects_inline = false;
            if !dropped_args.is_empty() {
                let removed_before_drop = reduction.removed_count;
                let effects = reduction.remove_dropped_arg_references(
                    ast,
                    context,
                    declarations,
                    &dropped_args,
                    &mut seen_dropped_args,
                );
                dropped_affects_inline = effects.affects_inline;
                if let Some(state) = trim_state.as_mut() {
                    state.note_dropped_args(
                        removed_before_drop,
                        reduction.removed_count,
                        effects.param_became_unused,
                    );
                }
            }
            if !inlined_wrappers && reduction.removed_count == before {
                break (options.side_effects.then_some(call_trimmed), iife_result);
            }
            reduction.reduce_with(
                ast,
                context,
                declarations,
                inlined_wrappers || dropped_affects_inline,
            );
        };
        if options.reduce_funcs {
            reduction.decide_moves(ast, context, &mut move_state);
        }
        let mut moved_calls = reduction.collect_moved_calls(ast, context, declarations);
        // A parameter that receives no argument reads `undefined`, which can
        // make a test constant, and dropping pure arguments can remove
        // references. The moves that the parameters depend on stay, so the
        // reductions continue from the moves decided so far.
        loop {
            let inlined = reduction.inlined.len();
            let removed_before = reduction.removed_count;
            let mut trimmed_args = FxHashMap::default();
            let mut dropped_args = Vec::new();
            reduction.parameters = match std::mem::replace(&mut prelim_iife, PrelimIife::None) {
                PrelimIife::Empty if moved_calls.is_empty() => FxHashMap::default(),
                PrelimIife::Empty => reduction.apply_prelim_iife(
                    ast,
                    context,
                    declarations,
                    None,
                    &moved_calls,
                    &mut trimmed_args,
                    &mut dropped_args,
                    &mut shorthand_values,
                ),
                PrelimIife::NonEmpty(boxed) => reduction.apply_prelim_iife(
                    ast,
                    context,
                    declarations,
                    Some(*boxed),
                    &moved_calls,
                    &mut trimmed_args,
                    &mut dropped_args,
                    &mut shorthand_values,
                ),
                PrelimIife::None => reduction.trailing_parameters(
                    ast,
                    context,
                    declarations,
                    &moved_calls,
                    &mut trimmed_args,
                    &mut dropped_args,
                    &mut shorthand_values,
                ),
            };
            let cached_prelim = prelim_trimmed.take();
            if let Some(state) = trim_state.as_mut() {
                if let Some(prelim) = cached_prelim.filter(|_| reduction.inlined.len() == inlined) {
                    merge_trimmed_args(&mut trimmed_args, prelim);
                    reduction.trim_moved_calls(
                        ast,
                        context,
                        declarations,
                        &moved_calls,
                        &mut trimmed_args,
                        &mut dropped_args,
                    );
                } else {
                    reduction.trim_call_arguments(
                        ast,
                        context,
                        declarations,
                        state,
                        &moved_calls,
                        &mut trimmed_args,
                        &mut dropped_args,
                    );
                }
            }
            reduction.trimmed_args = trimmed_args;
            let mut dropped_affects_inline = false;
            if !dropped_args.is_empty() {
                let removed_before_drop = reduction.removed_count;
                let effects = reduction.remove_dropped_arg_references(
                    ast,
                    context,
                    declarations,
                    &dropped_args,
                    &mut seen_dropped_args,
                );
                dropped_affects_inline = effects.affects_inline;
                if let Some(state) = trim_state.as_mut() {
                    state.note_dropped_args(
                        removed_before_drop,
                        reduction.removed_count,
                        effects.param_became_unused,
                    );
                }
            }
            let new_inlined = reduction.inlined.len() > inlined;
            let new_removed = reduction.removed_count > removed_before;
            if !new_removed && (!options.dead_code || !new_inlined) {
                break;
            }
            if options.reduce_vars && new_inlined && !reduction.recheck_extents.is_empty() {
                reduction.recollect_inline_candidates_in_extents(ast, context, declarations);
            }
            let removed = reduction.removed_count;
            reduction.reduce_with(
                ast,
                context,
                declarations,
                new_inlined || dropped_affects_inline,
            );
            // An omitted argument can expose a wrapper or settle a call
            // in an existing wrapper, even when the callee is an IIFE.
            let mut recheck_wrappers = options.inline
                && (returns_scanned < reduction.reduced_returns_len()
                    || (new_inlined && reduction.reduced_returns.is_some()));
            while recheck_wrappers {
                returns_scanned = reduction.reduced_returns_len();
                reduction.recollect_wrapper_candidates(ast, context, declarations);
                if !reduction.inline_wrappers(ast, context, declarations, &seen_dropped_args, true)
                {
                    break;
                }
                reduction.reduce(ast, context, declarations);
                recheck_wrappers = returns_scanned < reduction.reduced_returns_len();
            }
            let moved_before = reduction.moved.revision();
            let moved_applied = options.reduce_funcs
                && (reduction.removed_count != removed || new_removed)
                && reduction.decide_moves(ast, context, &mut move_state);
            if !moved_applied {
                if new_removed || reduction.removed_count != removed {
                    // Recompute final parameter/argument trimming with updated
                    // live uses if `reduce()` removed more code.
                    let mut trimmed_args = FxHashMap::default();
                    let mut dropped_args = Vec::new();
                    reduction.parameters = reduction.trailing_parameters(
                        ast,
                        context,
                        declarations,
                        &moved_calls,
                        &mut trimmed_args,
                        &mut dropped_args,
                        &mut shorthand_values,
                    );
                    if let Some(state) = trim_state.as_mut() {
                        reduction.trim_call_arguments(
                            ast,
                            context,
                            declarations,
                            state,
                            &moved_calls,
                            &mut trimmed_args,
                            &mut dropped_args,
                        );
                    }
                    reduction.trimmed_args = trimmed_args;
                    if !dropped_args.is_empty() {
                        reduction.remove_dropped_arg_references(
                            ast,
                            context,
                            declarations,
                            &dropped_args,
                            &mut seen_dropped_args,
                        );
                    }
                }
                break;
            }
            if reduction.moved.revision() != moved_before {
                moved_calls = reduction.collect_moved_calls(ast, context, declarations);
            }
        }
        if !reduction.wrapper_trimmed_args.is_empty() {
            let wrapper_trimmed_args = std::mem::take(&mut reduction.wrapper_trimmed_args);
            merge_trimmed_args(&mut reduction.trimmed_args, wrapper_trimmed_args);
        }
        if options.reduce_vars {
            reduction.resolve_aliases(ast, context, declarations, &mut shorthand_values);
            reduction.resolve_this_aliases(ast, context, declarations, &mut shorthand_values);
        }
        let semantic = context.semantic;
        for symbol in reduction.removed_symbols.iter() {
            let flags = semantic.symbol_flags(symbol);
            let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
            reduction.removed.insert(declaration.node);
            if flags.contains(SymbolFlags::FUNCTION) {
                reduction.functions.insert(declaration.node);
            } else if flags.contains(SymbolFlags::CLASS)
                && declarations.has_class(symbol, declaration.node)
            {
                reduction.classes.insert(declaration.node);
            } else if !reduction.constant_bindings.contains(declaration.node)
                && let Some((_, true)) = reduction.container(ast, context, declarations, symbol)
            {
                reduction.constant_bindings.insert(declaration.node);
            }
        }
        // The remaining candidates have initializers with side effects.
        for &symbol in &reduction.pending {
            let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
            if declarations.statement(symbol, declaration.node).is_some()
                && !reduction.is_used(semantic, symbol)
            {
                reduction.extracted.insert(declaration.node);
            }
        }
        // `collapse_vars` reads are collected by `collect_collapse_read` and
        // `collect_single_read_writes` in the symbol scan that follows.
        reduction
    }

    #[inline]
    pub(super) fn reduced_returns_len(&self) -> usize {
        self.reduced_returns.as_deref().map_or(0, FxHashMap::len)
    }

    /// Removes unused declarations, decides branches and moves, and
    /// inlines constants, until none of them finds more.
    fn reduce(
        &mut self,
        ast: &mut Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &mut Declarations,
    ) {
        self.reduce_with(ast, context, declarations, true);
    }

    /// Fixed-point reduction loop. `inline_may_change` tells whether any state
    /// read by `inline()` changed since the previous `reduce_with` call reached
    /// a fixed point, so callers whose changes cannot affect constant or record
    /// inlining skip redundant full-candidate scans when `decide_branches`,
    /// `remove_unreachable`, `remove_unused`, `update_moved`, and written
    /// candidate promotion make no further progress.
    fn reduce_with(
        &mut self,
        ast: &mut Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &mut Declarations,
        mut inline_may_change: bool,
    ) {
        let options = context.options;
        // Removing code can remove the writes that keep a binding from being
        // inlined, and inlining can make an initializer or a test constant.
        // Within one round, an initializer reads only bindings inlined before
        // it.
        let mut removed_references = usize::MAX;
        loop {
            if self
                .dormant_written
                .as_ref()
                .is_some_and(|dormant| !dormant.promoted.is_empty())
            {
                self.promote_written_candidates(context);
                inline_may_change = true;
            }
            let removed_before = self.removed_count;
            let branches_before = self.branches.len();
            let reduced_before = self.reduced_returns_len();
            let moved_cands_before = self.moved.candidates_len();
            let moved_pending_before = self.moved.pending_len();
            // A kept branch can move `var` declarations to the top level,
            // where they can be inlined.
            let joined = options.dead_code && self.reduce_branches(ast, context, declarations);
            let reduced_grew = self.reduced_returns_len() != reduced_before;
            if options.unused {
                self.remove_unused(ast, context, declarations);
            }
            // Removed code can leave a function with one use.
            if options.reduce_funcs {
                self.update_moved(ast, context, declarations);
            }
            if self
                .dormant_written
                .as_ref()
                .is_some_and(|dormant| !dormant.promoted.is_empty())
            {
                self.promote_written_candidates(context);
                inline_may_change = true;
            }
            if joined
                || reduced_grew
                || self.branches.len() != branches_before
                || self.removed_count != removed_before
                || self.moved.candidates_len() != moved_cands_before
                || self.moved.pending_len() != moved_pending_before
            {
                inline_may_change = true;
            }
            // A newly movable callee can settle a pending test even if
            // scalar inlining makes no progress.
            let retry_calls = self.reduced_returns.is_some()
                && !self.pending_branches.is_empty()
                && self.moved.candidates_len() != moved_cands_before;
            let try_inline = options.reduce_vars
                && inline_may_change
                && (self.removed_count != removed_references || joined || reduced_grew);
            removed_references = self.removed_count;
            let inlined = try_inline && self.inline(ast, context, declarations);
            if !inlined && !retry_calls {
                if !self.awaits_value || self.settles_tests {
                    break;
                }
                self.settles_tests = true;
            }
            inline_may_change = true;
        }
        self.settles_tests = false;
    }

    /// Decides which candidate functions move. A repeated decision applies
    /// only when every function that moved still moves, because
    /// reductions depend on those moves. Returns whether it applies.
    #[inline]
    fn decide_moves<'s, 'a>(
        &mut self,
        ast: &Ast<'a>,
        context: &Context<'s, 'a>,
        state: &mut Option<Box<MoveDecisionState<'s>>>,
    ) -> bool {
        if state.is_none() && !self.moved.has_candidates() {
            return true;
        }
        self.decide_moves_slow(ast, context, state)
    }

    #[inline(never)]
    fn decide_moves_slow<'s, 'a>(
        &mut self,
        ast: &Ast<'a>,
        context: &Context<'s, 'a>,
        state: &mut Option<Box<MoveDecisionState<'s>>>,
    ) -> bool {
        let mut moved = std::mem::take(&mut self.moved);
        let applied = moved.decide(
            ast,
            context,
            |symbol| {
                self.removed_symbols.contains(symbol)
                    || self.inlined_symbols.contains(symbol)
                    // A function expression loses an unused name.
                    || context.options.unused
                        && !context.options.keep_fn_names
                        && context
                            .semantic
                            .symbol_flags(symbol)
                            .contains(SymbolFlags::FUNCTION_EXPRESSION)
                        && context.semantic.uses(symbol).is_empty()
            },
            |id| {
                self.is_removed(id)
                    || self
                        .inlined_set
                        .contains(context.semantic.reference(id).node)
            },
            &self.removed_references,
            self.removed_count,
            state,
        );
        self.moved = moved;
        applied
    }

    /// Adds the functions that removed code leaves with one use as
    /// candidates to move.
    #[inline]
    fn update_moved(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        if !self.moved.has_pending() {
            return;
        }
        self.update_moved_slow(ast, context, declarations);
    }

    #[inline(never)]
    fn update_moved_slow(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let mut moved = std::mem::take(&mut self.moved);
        let semantic = context.semantic;
        moved.update(
            ast,
            context,
            declarations,
            |symbol| match self.live_uses.get(symbol.index()) {
                Some(&live) => live as usize,
                None => semantic.uses(symbol).len(),
            },
            |id| self.is_removed(id),
            |symbol| {
                self.lost_uses
                    .as_ref()
                    .is_none_or(|lost| lost.contains(symbol))
            },
        );
        self.moved = moved;
        match &mut self.lost_uses {
            Some(lost) => lost.clear(),
            None => self.lost_uses = Some(IdSet::default()),
        }
    }

    #[inline]
    pub(super) fn has_removed(&self) -> bool {
        self.removed_count > 0
    }

    pub(super) fn is_removed(&self, id: ReferenceId) -> bool {
        self.removed_references.contains(id)
    }

    /// The number of uses of `symbol` outside removed code.
    #[inline]
    pub(super) fn live_use_count(&self, semantic: &Semantic<'_>, symbol: SymbolId) -> usize {
        let count = match self.live_uses.get(symbol.index()) {
            Some(&live) => live as usize,
            None => semantic.uses(symbol).len(),
        };
        debug_assert_eq!(count, self.live_uses(semantic, symbol).count());
        count
    }

    /// Whether `symbol` has uses outside removed code.
    #[inline]
    pub(super) fn is_used(&self, semantic: &Semantic<'_>, symbol: SymbolId) -> bool {
        self.live_use_count(semantic, symbol) != 0
    }

    /// The uses of `symbol` outside removed code.
    pub(super) fn live_uses<'s>(
        &'s self,
        semantic: &'s Semantic<'_>,
        symbol: SymbolId,
    ) -> impl Iterator<Item = ReferenceId> + 's {
        semantic
            .uses(symbol)
            .iter()
            .copied()
            .filter(move |id| !self.is_removed(*id))
    }
}

/// Finds the references in a subtree.
pub(super) struct References<'a, 'b> {
    pub(super) ast: &'b Ast<'a>,
    pub(super) semantic: &'b Semantic<'a>,
    pub(super) found: Vec<ReferenceId>,
}

impl<'a> Visit<'a> for References<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        if let Some(id) = self.semantic.reference_of(node.node_id()) {
            self.found.push(id);
        }
    }

    #[inline]
    fn visit_jsx_identifier(&mut self, node: JsxIdentifier) {
        if let Some(id) = self.semantic.reference_of(node.node_id()) {
            self.found.push(id);
        }
    }

    #[inline]
    fn visit_export_specifier(&mut self, node: ExportSpecifier) {
        if let Some(local) = node.local(self.ast).as_identifier_name(self.ast)
            && let Some(id) = self.semantic.reference_of(local.node_id())
        {
            self.found.push(id);
        }
    }
}

/// Whether `scope` is in a function, a class, or a class static block that
/// is nested in `declared`.
pub(super) fn in_nested_code(semantic: &Semantic<'_>, scope: ScopeId, declared: ScopeId) -> bool {
    let mut ancestor = Some(scope);
    while let Some(id) = ancestor {
        if id == declared {
            return false;
        }
        let scope = semantic.scope(id);
        if matches!(
            scope.kind,
            ScopeKind::Function | ScopeKind::Class | ScopeKind::StaticBlock
        ) {
            return true;
        }
        ancestor = scope.parent;
    }
    false
}

/// Nearest enclosing execution container (`Function`, `Class`, `StaticBlock`,
/// `Module`, or `Global`) node for `scope`, matching `Compressor::nesting`.
pub(super) fn enclosing_container(semantic: &Semantic<'_>, scope: ScopeId) -> Option<NodeId> {
    let mut ancestor = Some(scope);
    while let Some(id) = ancestor {
        let scope = semantic.scope(id);
        if matches!(
            scope.kind,
            ScopeKind::Function
                | ScopeKind::Class
                | ScopeKind::StaticBlock
                | ScopeKind::Module
                | ScopeKind::Global
        ) {
            return Some(scope.node);
        }
        ancestor = scope.parent;
    }
    None
}

/// Whether a declarator's initializer is guaranteed to contain no identifier
/// references, so no use of its binding can lie within its extent.
#[inline]
fn init_has_no_references(ast: &Ast<'_>, init: Option<Expr>) -> bool {
    let Some(init) = init else {
        return true;
    };
    match ast.expr_data(init) {
        ExprData::NumericLiteral(_)
        | ExprData::StringLiteral(_)
        | ExprData::BooleanLiteral(_)
        | ExprData::NullLiteral(_)
        | ExprData::BigIntLiteral(_)
        | ExprData::ThisExpression(_)
        | ExprData::RegExpLiteral(_) => true,
        ExprData::UnaryExpression(unary) => matches!(
            ast.expr_data(unary.argument(ast)),
            ExprData::NumericLiteral(_)
                | ExprData::StringLiteral(_)
                | ExprData::BooleanLiteral(_)
                | ExprData::NullLiteral(_)
                | ExprData::BigIntLiteral(_)
        ),
        ExprData::ArrayExpression(array) => array.elements(ast).is_empty(),
        ExprData::ObjectExpression(object) => object.properties(ast).is_empty(),
        _ => false,
    }
}

/// Approximate printed length of a constant, or `None` for a BigInt.
pub(super) fn cost(value: Value<'_>, booleans: bool) -> Option<usize> {
    Some(match value {
        Value::Undefined => "void 0".len(),
        Value::Null => "null".len(),
        Value::Boolean(_) if booleans => "!0".len(),
        Value::Boolean(value) => if value { "true" } else { "false" }.len(),
        Value::Number(value) if value.is_nan() => "0/0".len(),
        Value::Number(value) if value.is_infinite() => usize::from(value < 0.0) + "1/0".len(),
        Value::Number(value) => {
            usize::from(value.is_sign_negative())
                + zmij_ecma::Buffer::new().format_finite(value.abs()).len()
        }
        // Quotes; escapes are not counted.
        Value::String(value) => value.len() + 2,
        Value::BigInt => return None,
    })
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_ast::{Lang, SourceType};
    use swc_next_ecma_codegen::{Comments, Options as GeneratorOptions, generate};
    use swc_next_ecma_parser::{CommentMode, NoTokenParserConfig, Options, Parser};

    use crate::{CompressOptions, Minifier, MinifierOptions};

    fn compress_source(source: &str, source_type: SourceType, options: &CompressOptions) -> String {
        let run = |input: &str| {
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
            Minifier::minify(
                &mut ast,
                MinifierOptions {
                    define: None,
                    compress: Some(options.clone()),
                    mangle: None,
                },
            );
            generate(
                &ast,
                GeneratorOptions {
                    minify: true,
                    comments: Comments::none(),
                    ..GeneratorOptions::default()
                },
            )
            .code
        };
        let output = run(source);
        assert_eq!(run(&output), output);
        output
    }

    fn compress_script(source: &str, options: &CompressOptions) -> String {
        compress_source(source, SourceType::Script, options)
    }

    fn compress_module(source: &str, options: &CompressOptions) -> String {
        compress_source(source, SourceType::Module, options)
    }

    #[test]
    fn dropped_parts_soundness() {
        let keep_classes = CompressOptions {
            keep_class_names: true,
            ..CompressOptions::default()
        };

        let input = "function outer(log, get) { var x = get(); var u = { a: x, b: x, MyClass: class { static { log(this.name); } } }; }";
        let kept_obj = compress_script(input, &keep_classes);
        assert!(kept_obj.contains("var x=get()") && kept_obj.contains("a:x,b:x"));
    }

    #[test]
    fn unreachable_annex_b_and_globals() {
        let defaults = CompressOptions::default();

        let input = "function f() { L: { { function g() { return 1; } } break L; let g; } return typeof g; }";
        let annex_b = compress_script(input, &defaults);
        assert!(annex_b.contains("let g"));

        let input = "function f(log) { const O = globalThis.Object; Reflect.defineProperty(O, 'x', { get() { log.push('g'); return 1; } }); const a = (log.push('a'), 2); Object.x; return a; }";
        let escaped_object = compress_script(input, &defaults);
        assert!(escaped_object.contains("a=(log.push(\"a\"),2)"));
    }

    #[test]
    fn option_gating_and_function_body_scope() {
        let defaults = CompressOptions::default();
        let no_reduce_funcs = CompressOptions {
            reduce_funcs: false,
            ..CompressOptions::default()
        };

        let input = "function o() { function id(a) { return a; } return [id(1), id(2)]; }";
        let wrapper = compress_script(input, &no_reduce_funcs);
        assert_eq!(wrapper, "function o(){return[1,2]}");

        let input = "function o(x) { function f(a) { return a; } return [f(x, 123), f(x, 456)]; }";
        let trimmed = compress_script(input, &no_reduce_funcs);
        assert!(!trimmed.contains("123") && !trimmed.contains("456"));

        let input = "function outer(x = 1) { function unused() {} return x; }";
        let default_param_unused = compress_script(input, &defaults);
        assert_eq!(default_param_unused, "function outer(x=1){return x}");
    }

    #[test]
    fn exposed_constant_inlining() {
        let defaults = CompressOptions::default();

        let output = compress_script("const a=1;console.log(a);", &defaults);
        assert_eq!(output, "const a=1;console.log(1);");

        let output = compress_module("export const a=1;console.log(a);", &defaults);
        assert_eq!(output, "export const a=1;console.log(1);");

        let output = compress_module("const a=1;export{a};console.log(a);", &defaults);
        assert_eq!(output, "const a=1;export{a};console.log(1);");

        let output = compress_script("const a=12345;console.log(a);", &defaults);
        assert_eq!(output, "const a=12345;console.log(a);");

        let output = compress_script("console.log(a);const a=1;", &defaults);
        assert_eq!(output, "console.log(a);const a=1;");

        let output = compress_script("let a=1;console.log(a);", &defaults);
        assert_eq!(output, "let a=1;console.log(a);");

        let output = compress_script("const a=1;eval(\"a\");console.log(a);", &defaults);
        assert_eq!(output, "const a=1;eval(\"a\"),console.log(a);");
    }

    #[test]
    fn hoisted_function_constant_inlining() {
        let defaults = CompressOptions::default();
        let top_level = CompressOptions {
            top_level: true,
            ..CompressOptions::default()
        };

        let input =
            "function m(ctx){var FLAG=1;function check(bits){return bits&FLAG}return[check,check]}";
        let output = compress_script(input, &defaults);
        assert_eq!(
            output,
            "function m(ctx){function check(bits){return bits&1}return[check,check]}"
        );

        let input = "function m(ctx){var TAG=\"[object Boolean]\";let byTag=function(x){switch(x){case TAG:return 1}};function run(v){return byTag(v)}return[run,run]}";
        let output = compress_script(input, &defaults);
        assert_eq!(
            output,
            "function m(ctx){function run(v){return(x=>{if(x===\"[object Boolean]\")return 1})(v)}return[run,run]}"
        );

        let input = "function m(a){var TAG=\"[object Boolean]\";let byTag=function(x){switch(x){case TAG:return a}};function run(a){return byTag(a)}return[run,run]}";
        let output = compress_script(input, &defaults);
        assert_eq!(
            output,
            "function m(a){function run(a){return byTag(a)}let byTag=function(x){if(x===\"[object Boolean]\")return a};return[run,run]}"
        );

        let input = "function m(ctx){var early=check(1);var FLAG=1;function check(bits){return bits&FLAG}return[early,check]}";
        let output = compress_script(input, &defaults);
        assert!(output.contains("var early=check(1),FLAG=1") && output.contains("bits&FLAG"));

        let input = "function m(ctx){var arr=[check];var FLAG=1;function check(bits){return bits&FLAG}return[arr,check]}";
        let output = compress_script(input, &defaults);
        assert!(output.contains("FLAG=1") && output.contains("bits&FLAG"));

        let input = "function m(){var FLAG=1;function check(n){return n?check(n-1):FLAG}return[check,check]}";
        let output = compress_script(input, &defaults);
        assert_eq!(
            output,
            "function m(){function check(n){return n?check(n-1):1}return[check,check]}"
        );

        let input = "function m(){var FLAG=1;function g(n){return n?h(n-1):0}function h(n){return n?g(n-1):FLAG}return[g,h]}";
        let output = compress_script(input, &defaults);
        assert_eq!(
            output,
            "function m(){function g(n){return n?h(n-1):0}function h(n){return n?g(n-1):1}return[g,h]}"
        );

        let input = "function m(){var early=g(1);var FLAG=1;function g(n){return n?h(n-1):0}function h(n){return n?g(n-1):FLAG}return[early,g,h]}";
        let output = compress_script(input, &defaults);
        assert!(output.contains("FLAG=1") && output.contains(":FLAG"));

        let input = "function m(ctx){if(false)check(1);var FLAG=1;function check(bits){return bits&FLAG}return[check,check]}";
        let output = compress_script(input, &defaults);
        assert_eq!(
            output,
            "function m(ctx){function check(bits){return bits&1}return[check,check]}"
        );

        let input = "function m(ctx){var FLAG=1;function check(bits){return bits&FLAG}eval(\"\");return[check,check]}";
        let output = compress_script(input, &defaults);
        assert!(output.contains("var FLAG=1") && output.contains("bits&FLAG"));

        let input = "function m(o){var FLAG=1;function check(bits){return bits&FLAG}with(o){}return[check,check]}";
        let output = compress_script(input, &defaults);
        assert!(output.contains("var FLAG=1") && output.contains("bits&FLAG"));

        let input = "var FLAG=1;export function check(bits){return bits&FLAG}";
        let output = compress_module(input, &top_level);
        assert!(output.contains("var FLAG=1") && output.contains("bits&FLAG"));

        let input = "function m(ctx){var FLAG=1;function check(bits){return bits&FLAG}function check(bits){return bits&FLAG}return[check,check]}";
        let output = compress_script(input, &defaults);
        assert!(output.contains("var FLAG=1") && output.contains("bits&FLAG"));

        let input = "function m(){\"use strict\";{const FLAG=1;function check(bits){return bits&FLAG}return[check,check]}}";
        let output = compress_script(input, &defaults);
        assert_eq!(
            output,
            "function m(){\"use strict\";{function check(bits){return bits&1}return[check,check]}}"
        );

        let input = "function m(){\"use strict\";{var early=check(1);const FLAG=1;function check(bits){return bits&FLAG}return[early,check]}}";
        let output = compress_script(input, &defaults);
        assert!(output.contains("FLAG=1") && output.contains("bits&FLAG"));

        let input = "function m(){var early=run(1);let byTag=function(x){return x+1};function run(v){return byTag(v)}return[early,run]}";
        let output = compress_script(input, &defaults);
        assert!(output.contains("let byTag=") && output.contains("return byTag(v)"));

        let input = "function m(){function drop(x){}drop(run);let byTag=function(x){return x+1};function run(v){return byTag(v)}return[run,run]}";
        let output = compress_script(input, &defaults);
        assert_eq!(
            output,
            "function m(){function run(v){return v+1}return[run,run]}"
        );
    }

    #[test]
    fn unused_group_updates() {
        let defaults = CompressOptions::default();

        let output = compress_script(
            "function f(ext){let flag=false;if(flag)ext(a);function a(){return b()+b()}function b(){return a()+a()}return 1}",
            &defaults,
        );
        assert_eq!(output, "function f(ext){return 1}");

        let output = compress_script(
            "function f(ext){let flag=false;function stay(){return a()+a()}function a(){return b()+b()}function b(){return a()+a()}if(flag)ext(stay);return 1}",
            &defaults,
        );
        assert_eq!(output, "function f(ext){return 1}");

        let output = compress_script(
            "function f(ext){let flag=false;function a(){return b()+b()}function b(){return a()+a()}var x=ext(a);if(flag)ext(x);return 1}",
            &defaults,
        );
        assert!(output.contains("ext(a)") && output.contains("function a"));

        let output = compress_script(
            "function f(ext){const ok=false;function stay(){var x=ext(a);if(ok)ext(x);return 1}function a(){return b()+b()}function b(){return a()+a()}if(ok)ext(stay);return 1}",
            &defaults,
        );
        assert_eq!(output, "function f(ext){return 1}");

        let output = compress_script(
            "function f(ext){let flag=false;function make(fn){return()=>fn()}function a(){return b()+b()}function b(){return a()+a()}const lazy1=make(a),lazy2=make(b);if(flag)ext(lazy1,lazy2);return 1}",
            &defaults,
        );
        assert_eq!(output, "function f(ext){return 1}");
    }
}
