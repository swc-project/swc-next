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

use std::cell::RefCell;

use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrayPattern, ArrowFunctionBodyData, ArrowFunctionExpression,
    AssignmentExpression, AssignmentOperator, AssignmentPattern, AssignmentTarget, Ast, AstWtf8,
    BinaryOperator, BindingIdentifier, BindingPattern, BindingPatternData, BindingProperty,
    BindingRestElement, BlockStatement, CallExpression, CatchClause, Class, ClassBody,
    ClassElementData, ClassType, CommentKind, ConditionalExpression, Decl, DeclData, Decorator,
    ExportDefaultDeclarationKind, ExportSpecifier, Expr, ExprData, ForStatementInitData,
    FormalParameter, FormalParameterItemData, FormalParameterPatternData, FormalParameters,
    Function, FunctionBody, FunctionType, IdentifierReference, ImportDeclarationSpecifierData,
    JsxIdentifier, LogicalExpression, LogicalOperator, MemberExpression, NodeId, NodeKind,
    NodeKindData, ObjectPropertyKindData, PrivateIdentifier, Program, PropertyKeyData,
    PropertyKind, ScopeId, SequenceExpression, SimpleAssignmentTarget, SimpleAssignmentTargetData,
    StaticBlock, Stmt, StmtData, SubRange, SymbolId, TsMethodDefinition, UnaryOperator,
    VariableDeclaration, VariableDeclarator, VariableKind, Visit, VisitWith,
};
use swc_next_ecma_semantic::{
    Declaration, NameResolution, ReferenceId, Semantic, Symbol, SymbolFlags, scope::ScopeKind,
};

use super::{
    effects::{
        class_members, heritage_runs_code, may_have_side_effects, may_have_side_effects_with,
        pure_arguments,
    },
    iife,
    inline::{LiveUses, MoveDecisionState, MovedFunctions, folded, noinline, pure_annotation},
    order::{Extent, TreeOrder},
    parameters, parameters_end,
    value::{Value, skip_parentheses},
};
use crate::{CompressOptions, dynamic::DynamicScopes, id_set::IdSet, mangle::Renames};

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

/// Body of a trivial local wrapper function whose direct calls can be
/// inlined without cloning AST nodes.
#[derive(Clone, Copy)]
pub(super) enum WrapperBody {
    /// Returns the argument at the given parameter index (`function id(a, b) { return b }`).
    /// When `keep_trailing` is true, trailing arguments after `index` may have side effects
    /// and must be preserved before the returned expression (which reduction proved constant).
    Param { index: usize, keep_trailing: bool },
    /// Returns a compile-time constant (`function c() { return 1 }`, `function noop() {}`).
    Constant(Constant),
}

#[derive(Clone, Copy)]
struct WrapperCandidate {
    symbol: SymbolId,
    binding: NodeId,
    function: Function,
    kind: WrapperKind,
}

#[derive(Clone, Copy)]
enum WrapperKind {
    Param(usize),
    Expr(Expr),
    Empty,
}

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
    call: NodeId,
    arg_len: u32,
}

/// Cached preliminary IIFE parameter-trimming results carried from the
/// pre-move loop into the first post-move iteration when `keep_fargs` is set.
struct PrelimIifeData {
    kept: FxHashMap<NodeId, parameters::Kept>,
    undefined: Vec<(NodeId, SymbolId)>,
    trimmed_args: FxHashMap<NodeId, parameters::TrimmedArgs>,
}

enum PrelimIife {
    None,
    /// Preliminary IIFE calls were inspected and produced no parameter or
    /// argument trims.
    Empty,
    NonEmpty(Box<PrelimIifeData>),
}

/// The calls whose callee is a function that moves to that use.
#[derive(Default)]
struct MovedCalls {
    calls: Vec<parameters::Iife>,
    /// The list that holds the parameters of `calls`.
    symbols: Vec<u32>,
}

/// Reusable state across `Reduction::trim_call_arguments` calls within one
/// `Reduction::build`.
struct TrimState {
    /// By the index of the function in `Declarations::function_list`.
    functions: Vec<TrimFunction>,
    /// The most arguments that a call of each function can have without
    /// arguments to drop, by the same index. Dynamic lookup can only raise
    /// the limit, so the calls within the limit are skipped without it.
    limits: Vec<u32>,
    /// The calls with arguments of the functions.
    calls: Option<Vec<TrimCall>>,
}

impl TrimState {
    fn new(declarations: &Declarations) -> Self {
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
            calls: None,
        }
    }

    /// The calls with arguments whose callee is a function declaration with
    /// one recorded declaration, in tree order.
    fn collect_calls(
        context: &Context<'_, '_>,
        declarations: &Declarations,
        reduction: &Reduction,
    ) -> Vec<TrimCall> {
        let semantic = context.semantic;
        let mut calls = Vec::new();
        for call in declarations
            .callee_calls
            .iter()
            .filter(|call| declarations.callees.contains(call.callee))
            .chain(&declarations.sequence_callee_calls)
        {
            if call.arguments == 0 {
                continue;
            }
            let Some(ref_id) = semantic.reference_of(call.callee) else {
                continue;
            };
            if reduction.is_removed(ref_id) {
                continue;
            }
            let NameResolution::Resolved(symbol) = semantic.reference(ref_id).resolution() else {
                continue;
            };
            let Some(function) = declarations.function_index(symbol) else {
                continue;
            };
            calls.push(TrimCall {
                ref_id,
                symbol,
                function: function as u32,
                call: call.call,
                arg_len: call.arguments,
            });
        }
        calls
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
        let flags = semantic.symbol(symbol).flags;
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

#[derive(Default)]
pub(super) struct Reduction {
    /// The parameters that each function keeps, by function node.
    pub(super) parameters: FxHashMap<NodeId, parameters::Kept>,
    /// The arguments that each call keeps after dropping unused trailing pure
    /// arguments and middle IIFE arguments, by call node.
    pub(super) trimmed_args: FxHashMap<NodeId, parameters::TrimmedArgs>,
    /// Direct calls to trivial multi-call local wrapper functions to inline,
    /// by call node.
    pub(super) wrapper_calls: FxHashMap<NodeId, WrapperBody>,
    /// Candidate trivial local wrapper functions collected before reduction.
    wrapper_candidates: Vec<WrapperCandidate>,
    /// Lazily populated map from callee reference node to its `CallExpression`
    /// node, restricted to wrapper candidates' callee uses.
    wrapper_callee_calls: FxHashMap<NodeId, NodeId>,
    /// Whether `wrapper_callee_calls` has been populated for the surviving
    /// wrapper candidates.
    wrapper_callee_calls_built: bool,
    /// Bindings whose declarations the traversal removes.
    pub(super) removed: IdSet<NodeId>,
    /// Names of the removed function declarations.
    pub(super) functions: IdSet<NodeId>,
    /// Lazily computed eligibility of local function declarations for
    /// `call_constant` / `call_may_become_constant`, by symbol.
    inlinable_functions: RefCell<FxHashMap<SymbolId, InlinableFn>>,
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
    /// Keys of `inlined`, tested before hashing during constant evaluation.
    pub(super) inlined_set: IdSet<NodeId>,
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
    /// Uninitialized local `var`/`let` bindings with one live read and only
    /// plain assignments, whose final assignment and declarator can drop
    /// together once conditional hoisting merges all writes into one.
    pub(super) single_writes: super::collapse::SingleWrites,
    /// Function expressions and arrow functions in initializers of bindings
    /// that `collapse_vars` can move into a read.
    pub(super) collapse_functions: Vec<NodeId>,
    /// Reads in functions and classes that would let `collapse_vars` move
    /// a value into them if they were not nested. A call that becomes the
    /// value of its function would leave such a read for a second pass, so
    /// `inline` keeps the call; see `iife`.
    pub(super) nested_collapse_reads: IdSet<NodeId>,
    /// Assignments that the traversal replaces with their right-hand sides.
    pub(super) dropped_writes: IdSet<NodeId>,
    /// Reads in the unused values of removed writes, which the traversal
    /// drops as reads without side effects.
    pub(super) dropped_reads: IdSet<NodeId>,
    /// Reads of lexical function bindings that cannot run before initialization.
    initialized_function_reads: IdSet<NodeId>,
    /// Bindings with writes that can go away with their declarations.
    write_only: IdSet<SymbolId>,
    /// Assignments by target reference, including the receiver of a dead property write.
    writes: FxHashMap<NodeId, Write>,
    removed_symbols: IdSet<SymbolId>,
    /// The names in `Declarations::block_functions`.
    block_functions: FxHashSet<Vec<u8>>,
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
    /// Statements that follow a `return`, `throw`, `break`, or `continue`
    /// in their list, which the traversal removes; see
    /// `remove_unreachable`.
    pub(super) unreachable: IdSet<NodeId>,
    /// Number of decided `if` branches in `branches`; `always_jumps` only
    /// reads `IfStatement` entries.
    decided_if_count: usize,
    /// Number of decided `if` branches when statement lists were last checked for jumps.
    unreachable_branches: Option<usize>,
    /// Branches whose tests are not constant yet.
    pending_branches: Vec<NodeId>,
    /// Function extents whose trailing parameters were newly inlined, requiring
    /// branches inside them to be rechecked.
    recheck_extents: Vec<Extent>,
    /// The statements and expressions in code that the decided branches
    /// skip, and the declarators in it.
    dead: IdSet<NodeId>,
    /// The number of inlined reads when branches were last decided, plus
    /// one. Tests read only constants, so they change only with new ones.
    decided_with: usize,
}

/// Lazily cached eligibility of a function declaration for `call_constant`.
#[derive(Clone, Copy)]
enum InlinableFn {
    No,
    /// Passed cheap shape checks; `uses_function_context` and read-only checks
    /// are deferred until a call actually has all-constant arguments.
    Maybe(Function, FormalParameters, Expr),
    Yes(FormalParameters, Expr),
}

/// Result of single-pass constant evaluation.
enum Eval<'a> {
    /// The expression evaluates to a constant now.
    Constant(Value<'a>),
    /// The expression is not constant yet, but may become constant when more
    /// bindings are inlined.
    Pending,
    /// The expression is not constant and can never become constant.
    Never,
}

/// What the traversal does with a branch.
enum BranchDecision {
    /// The test is not constant yet.
    Pending,
    /// The traversal keeps the branch.
    Never,
    /// The test is constant. `first` tells whether the traversal keeps the
    /// first branch, and `dead` holds the code that it removes.
    Decided {
        first: bool,
        dead: [Option<Skipped>; 2],
    },
}

/// Code that a decided branch skips.
#[derive(Clone, Copy)]
enum Skipped {
    Stmt(Stmt),
    Expr(Expr),
}

/// The code that removing an unused declaration removes.
#[derive(Clone, Copy)]
enum Container {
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
enum UnusedState {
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

/// Classification of a symbol that `unused` can remove.
enum RemovableKind {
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

/// A binding declared once, with an initializer that runs before every
/// statement that follows it.
#[derive(Clone, Copy)]
struct InlineCandidate {
    /// The `var` declaration that holds the declarator, which must be in
    /// `Declarations::top_level`.
    holder: Option<NodeId>,
    declarator: VariableDeclarator,
    extent: Extent,
    symbol: SymbolId,
    binding: NodeId,
    scope: ScopeId,
    init: Expr,
}

/// Metadata for a collected statement list.
#[derive(Clone, Copy)]
pub(super) struct StatementListInfo {
    pub(super) list: SubRange<Stmt>,
    pub(super) function_body: bool,
    pub(super) async_generator: bool,
}

/// Compact tag encoding for `Declarations::symbol_decls`, indexed by `SymbolId`.
const DECL_EMPTY: u32 = 0;
const DECL_OVERFLOW: u32 = u32::MAX;
const DECL_TAG_MASK: u32 = 0b111 << 29;
const DECL_INDEX_MASK: u32 = !DECL_TAG_MASK;
const DECL_TAG_DECLARATOR: u32 = 1 << 29;
const DECL_TAG_FUNC_DECLARATOR: u32 = 2 << 29;
const DECL_TAG_FUNCTION: u32 = 3 << 29;
const DECL_TAG_CLASS: u32 = 4 << 29;

/// The declarations of the AST that removal and inlining inspect, found in
/// one walk of the tree. Nodes that a transform detached from the tree stay
/// in the arena, but they are not found.
#[derive(Default)]
pub(super) struct Declarations {
    /// Nested statement lists in tree order, for unreachable-code and return-guard analysis.
    pub(super) statement_lists: Vec<StatementListInfo>,
    /// Per-symbol tagged index into `declarator_list`, `function_list`, or
    /// `class_list`, or `DECL_OVERFLOW` when a symbol has multiple declarations
    /// and falls back to the `overflow_*` maps.
    symbol_decls: Vec<u32>,
    /// Single-symbol declarators, referenced by `symbol_decls`.
    declarator_list: Vec<(NodeId, Declarator)>,
    /// Single-symbol function declarations with their parameters, referenced
    /// by `symbol_decls`. Entries spilled into `overflow_functions` become
    /// `None`.
    function_list: Vec<(NodeId, Option<Function>, parameters::ParamList)>,
    /// Single-symbol class declarations, referenced by `symbol_decls`.
    class_list: Vec<(NodeId, Class)>,
    /// Fallback for redeclared symbols or bindings without a symbol.
    overflow_declarators: FxHashMap<NodeId, Option<Declarator>>,
    overflow_functions: FxHashMap<NodeId, Option<Function>>,
    overflow_classes: FxHashMap<NodeId, Option<Class>>,
    /// Declarations in loop heads, which are not statements.
    loop_heads: IdSet<NodeId>,
    /// `var` declarations directly in a function body or a program, or in
    /// a block or a kept branch of an `if` that runs whenever such a
    /// statement would, which run before any statement that follows them.
    /// A repeated pass sees the same declarations here. The traversal can join these blocks and branches
    /// into the enclosing list, but a block with lexical declarations stays,
    /// and a function that moves out of it must not read them; see
    /// `inline::scopes_left`.
    pub(super) top_level: IdSet<NodeId>,
    /// `if` statements that run whenever a statement of a function body or a
    /// program would. The branch that a constant test keeps does too.
    top_level_ifs: IdSet<NodeId>,
    /// `var` declarations that can join `top_level`: those in the `if`
    /// branches of a function body or a program, and in the blocks and `if`
    /// branches in them.
    joinable: IdSet<NodeId>,
    /// `if`, `while`, and `for` statements, and conditional and logical
    /// expressions, whose tests may become constant, paired with their
    /// pre-order start positions.
    pub(super) branches: Vec<(NodeId, u32)>,
    /// Calls with `/* #__PURE__ */` annotations whose values expression
    /// statements leave unused. The traversal keeps only their arguments.
    unused_calls: Vec<Expr>,
    /// References that are the callee of a call that is not optional.
    pub(super) callees: IdSet<NodeId>,
    /// The calls whose callee is a reference, optional or not.
    callee_calls: Vec<CalleeCall>,
    /// Non-optional calls whose callee is a sequence ending in a reference,
    /// with that trailing reference as the callee.
    sequence_callee_calls: Vec<CalleeCall>,
    /// References that are the callee of a call, optional or not, annotated
    /// with `/*@__NOINLINE__*/` or `/*#__NOINLINE__*/`.
    pub(super) noinline: IdSet<NodeId>,
    /// Operands of `delete`.
    pub(super) deleted: IdSet<NodeId>,
    /// Extents of loop statements.
    pub(super) loops: Vec<Extent>,
    /// Tree positions of private names, such as `#a` in `b.#a`, sorted.
    private_names: Vec<u32>,
    /// Names of function declarations in blocks. Outside strict code, such
    /// a function also binds its name in the enclosing function unless a
    /// `let` or `const` of the name in an enclosing block prevents it.
    block_functions: FxHashSet<Vec<u8>>,
    /// Calls whose callee is a function expression.
    pub(super) iife_calls: Vec<parameters::Iife>,
    /// The list that holds the parameters of `function_list` and of
    /// `iife_calls`.
    param_symbols: Vec<u32>,
    /// The scope of each function and arrow function that has parameters,
    /// with its `parameters_end` value.
    pub(super) parameter_ends: Vec<(ScopeId, u32)>,
    /// Calls of function expressions or arrow functions that initialize a
    /// variable declarator.
    pub(super) iife_inits: Vec<CallExpression>,
    /// Function expressions and arrow functions that can reach a call callee
    /// without being moved by `reduce_funcs` or `collapse_vars` declarators:
    /// those in compound call callees, return values, arrow expression bodies,
    /// or plain identifier assignments.
    pub(super) inline_candidates: Vec<NodeId>,
    /// Plain writes to a name, as in `a = b`, with the target reference.
    writes: Vec<(NodeId, Write)>,
    /// Unused assignments to static function properties, with receiver reference.
    property_writes: Vec<(NodeId, AssignmentExpression)>,
    /// Globals from `collapse::stable_global_index` written through a member
    /// property, as in `globalThis.Object = a` or `globalThis.Object.assign = a`.
    pub(super) patched_globals: u32,
    /// Global numeric functions from `builtins::numeric_global_bit` written or
    /// deleted through a member property, as in `globalThis.isNaN = f`.
    pub(super) patched_numeric_globals: u32,
    /// `IdentifierReference` nodes in non-escaping positions for
    /// `collapse::Builder` (an unwritten member object, a call or `new`
    /// callee, a `typeof` operand, or a binary operand).
    pub(super) safe_global_reads: IdSet<NodeId>,
    /// First enclosing function node directly containing a `typeof` expression
    /// (stored inline to avoid a `Vec` allocation on single-function files).
    pub(super) typeof_fn: Option<NodeId>,
    /// Additional enclosing function nodes directly containing a `typeof`
    /// expression.
    pub(super) typeof_functions: Vec<NodeId>,
}

/// A call with the reference that it calls and the number of its arguments.
#[derive(Clone, Copy)]
struct CalleeCall {
    callee: NodeId,
    call: NodeId,
    arguments: u32,
}

/// An assignment whose right-hand side survives removal of its target.
#[derive(Clone, Copy)]
struct Write {
    assignment: AssignmentExpression,
    /// Whether the value of the assignment is unused: it is the expression
    /// of an expression statement or an item of a sequence whose value is
    /// unused, other than the last.
    unused: bool,
}

/// Statement position within the current function body or program, for
/// collecting `Declarations::top_level`, `top_level_ifs`, and `joinable` in the
/// same DFS walk without a second pass.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TopLevelState {
    /// Inside a loop, `try`, `switch`, `with`, labeled statement, export, etc.
    None,
    /// Directly in a `Program` or `FunctionBody` (or an unlabeled block in one).
    TopLevel,
    /// Inside an `if` branch of a `TopLevel` statement (or blocks/`if`s in it).
    Joinable,
}

const SCAN_STATEMENT_LISTS: u16 = 1 << 0;
const SCAN_BRANCHES: u16 = 1 << 1;
const SCAN_CONDITIONALS: u16 = 1 << 2;
const SCAN_REDUCE_FUNCS: u16 = 1 << 3;
const SCAN_INLINE: u16 = 1 << 4;
const SCAN_WRITES: u16 = 1 << 5;
const SCAN_PROPERTY_WRITES: u16 = 1 << 6;
const SCAN_UNUSED_ASSIGNMENTS: u16 = 1 << 7;
const SCAN_NOINLINE: u16 = 1 << 8;
const SCAN_PURE: u16 = 1 << 9;
const SCAN_TRACK_GLOBALS: u16 = 1 << 10;
const SCAN_LOOPS: u16 = 1 << 11;
const SCAN_RETURN_GUARDS: u16 = 1 << 12;
const SCAN_TYPEOFS: u16 = 1 << 13;
const SCAN_CALLEES: u16 = 1 << 14;

const NAMESPACE_GLOBAL_MASK: u32 = (1 << super::collapse::STABLE_NAMESPACES) - 1;
const PROTO_GLOBAL_MASK: u32 =
    (1 << super::collapse::STRING_INDEX) | (1 << super::collapse::ARRAY_INDEX);

/// Walks the tree for `Declarations::scan`.
struct Scan<'a, 'b> {
    ast: &'b Ast<'a>,
    semantic: &'b Semantic<'a>,
    order: TreeOrder,
    flags: u16,
    top_level_state: TopLevelState,
    async_generator: bool,
    enclosing_fn: Option<NodeId>,
    /// Assignments whose values are unused, pushed in reverse child order on
    /// entering the enclosing expression statement or sequence so each sits on
    /// top when its assignment exits.
    unused_assignments: Vec<NodeId>,
    declarations: Declarations,
}

#[inline]
fn unwrap_parens(ast: &Ast<'_>, expr: Expr) -> Expr {
    if ast.node_kind(expr.node_id()) == NodeKind::ParenthesizedExpression {
        skip_parentheses(ast, expr)
    } else {
        expr
    }
}

#[inline]
fn maybe_collect_callable(ast: &Ast<'_>, expr: Expr, out: &mut Vec<NodeId>) {
    if matches!(
        ast.node_kind(expr.node_id()),
        NodeKind::Function
            | NodeKind::ArrowFunctionExpression
            | NodeKind::ParenthesizedExpression
            | NodeKind::ConditionalExpression
            | NodeKind::LogicalExpression
            | NodeKind::SequenceExpression
            | NodeKind::AssignmentExpression
            | NodeKind::ChainExpression
    ) {
        collect_callable(ast, expr, out);
    }
}

impl Scan<'_, '_> {
    #[inline]
    fn flag(&self, bit: u16) -> bool {
        self.flags & bit != 0
    }

    /// Records the value of `parameters_end` for `function`, after the walk
    /// numbered its parameters. Without parameters, nothing asks for the end.
    /// A separate body scope exists only when the parameters contain
    /// expressions, so a function or block-body arrow without one records `0`.
    /// An expression-body arrow without one is left for `parameters_end`, which
    /// checks its parameters for expressions.
    #[inline]
    fn record_parameters_end(&mut self, function: NodeId, extent: Extent, expression_body: bool) {
        if extent.end - extent.start <= 1 {
            return;
        }
        let Some(scope) = self.semantic.scope_of(function) else {
            return;
        };
        let end = if self.semantic.scope(scope).function_body.is_some() {
            extent.end
        } else if expression_body {
            return;
        } else {
            0
        };
        self.declarations.parameter_ends.push((scope, end));
    }

    /// Pushes the target assignment of an unused expression onto
    /// `unused_assignments`, following parentheses and the last item of
    /// sequences.
    #[inline]
    fn push_unused(&mut self, mut expr: Expr) {
        let ast = self.ast;
        loop {
            match ast.node_kind(expr.node_id()) {
                NodeKind::AssignmentExpression => {
                    self.unused_assignments.push(expr.node_id());
                    return;
                }
                NodeKind::ParenthesizedExpression => {
                    expr = skip_parentheses(ast, expr);
                }
                NodeKind::SequenceExpression => {
                    let ExprData::SequenceExpression(sequence) = ast.expr_data(expr) else {
                        unreachable!();
                    };
                    let Some(id) = sequence.expressions(ast).iter().next_back() else {
                        return;
                    };
                    expr = ast.get_node_in_sub_range(id);
                }
                _ => return,
            }
        }
    }

    #[inline]
    fn is_property_write_candidate(&self, receiver: NodeId) -> bool {
        let Some(id) = self.semantic.reference_of(receiver) else {
            return false;
        };
        self.semantic.reference_candidates(id).any(|symbol| {
            let flags = self.semantic.symbol(symbol).flags;
            if flags.intersects(
                SymbolFlags::PARAMETER
                    | SymbolFlags::CATCH_VAR
                    | SymbolFlags::FUNCTION_EXPRESSION
                    | SymbolFlags::CLASS_EXPRESSION
                    | SymbolFlags::ANY_IMPORT,
            ) {
                return false;
            }
            if flags.contains(SymbolFlags::FUNCTION) {
                return self.semantic.declarations(symbol).nth(1).is_none();
            }
            self.declarations.is_function_var(symbol)
        })
    }

    /// Records `String.prototype` and `Array.prototype` (including
    /// namespace-qualified accesses such as `globalThis.Array.prototype`),
    /// whose methods the program may replace.
    #[cold]
    #[inline(never)]
    fn record_prototype_patch(&mut self, object: Expr) {
        let ast = self.ast;
        let name = match ast.expr_data(unwrap_parens(ast, object)) {
            ExprData::IdentifierReference(object) => Some(ast.get_utf8(object.name(ast))),
            ExprData::MemberExpression(object) => super::calls::property_name(ast, object),
            _ => None,
        };
        match name {
            Some("String") => {
                self.declarations.patched_globals |= 1 << super::collapse::STRING_INDEX;
            }
            Some("Array") => {
                self.declarations.patched_globals |= 1 << super::collapse::ARRAY_INDEX;
            }
            _ => {}
        }
    }

    #[inline]
    fn walk_safe_global_expr(&mut self, expr: Expr) {
        let ast = self.ast;
        let inner = unwrap_parens(ast, expr);
        let id = inner.node_id();
        match ast.kind_data(id) {
            NodeKindData::IdentifierReference(_) => {
                self.order.leaf(id);
                if self.flag(SCAN_TRACK_GLOBALS) {
                    self.declarations.safe_global_reads.insert(id);
                }
            }
            NodeKindData::NumericLiteral(_)
            | NodeKindData::StringLiteral(_)
            | NodeKindData::BooleanLiteral(_)
            | NodeKindData::NullLiteral(_)
            | NodeKindData::ThisExpression(_)
            | NodeKindData::Super(_)
            | NodeKindData::BigIntLiteral(_)
            | NodeKindData::RegExpLiteral(_)
            | NodeKindData::MetaProperty(_) => {}
            _ => self.walk_expr_id(id),
        }
    }

    #[inline]
    fn walk_member_object(&mut self, object: Expr) {
        let ast = self.ast;
        let inner = unwrap_parens(ast, object);
        let id = inner.node_id();
        match ast.kind_data(id) {
            NodeKindData::IdentifierReference(_) => {
                self.order.leaf(id);
                if self.flag(SCAN_TRACK_GLOBALS) {
                    self.declarations.safe_global_reads.insert(id);
                }
            }
            NodeKindData::MemberExpression(inner_member) => {
                self.walk_member_expression(inner_member, true);
            }
            NodeKindData::NumericLiteral(_)
            | NodeKindData::StringLiteral(_)
            | NodeKindData::BooleanLiteral(_)
            | NodeKindData::NullLiteral(_)
            | NodeKindData::ThisExpression(_)
            | NodeKindData::Super(_)
            | NodeKindData::BigIntLiteral(_)
            | NodeKindData::RegExpLiteral(_)
            | NodeKindData::MetaProperty(_) => {}
            _ => self.walk_expr_id(id),
        }
    }

    #[inline]
    fn walk_member_expression(&mut self, mut member: MemberExpression, mut is_member_object: bool) {
        let ast = self.ast;
        let track_globals = self.flag(SCAN_TRACK_GLOBALS);
        loop {
            let object = member.object(ast);
            let prop_id = member.property(ast).node_id();
            let prop_kind = ast.kind_data(prop_id);

            if track_globals {
                let patched = self.declarations.patched_globals;
                let check_namespace =
                    !is_member_object && (patched & NAMESPACE_GLOBAL_MASK) != NAMESPACE_GLOBAL_MASK;
                let check_proto = (patched & PROTO_GLOBAL_MASK) != PROTO_GLOBAL_MASK;
                if check_namespace || check_proto {
                    let bytes = match prop_kind {
                        NodeKindData::IdentifierName(ident) => {
                            Some(ast.get_utf8(ident.name(ast)).as_bytes())
                        }
                        NodeKindData::StringLiteral(literal) => {
                            Some(ast.get_wtf8(literal.value(ast)).as_bytes())
                        }
                        _ => None,
                    };
                    if let Some(bytes) = bytes {
                        if check_namespace
                            && let Some(index) = super::collapse::stable_global_index(bytes)
                            && index < super::collapse::STABLE_NAMESPACES
                        {
                            self.declarations.patched_globals |= 1 << index;
                        } else if check_proto && bytes == b"prototype" {
                            self.record_prototype_patch(object);
                        }
                    }
                }
            }

            if matches!(prop_kind, NodeKindData::IdentifierName(_)) {
                let inner = unwrap_parens(ast, object);
                let inner_id = inner.node_id();
                match ast.kind_data(inner_id) {
                    NodeKindData::MemberExpression(inner_member) => {
                        member = inner_member;
                        is_member_object = true;
                        continue;
                    }
                    NodeKindData::IdentifierReference(_) => {
                        self.order.leaf(inner_id);
                        if track_globals {
                            self.declarations.safe_global_reads.insert(inner_id);
                        }
                        return;
                    }
                    NodeKindData::NumericLiteral(_)
                    | NodeKindData::StringLiteral(_)
                    | NodeKindData::BooleanLiteral(_)
                    | NodeKindData::NullLiteral(_)
                    | NodeKindData::ThisExpression(_)
                    | NodeKindData::Super(_)
                    | NodeKindData::BigIntLiteral(_)
                    | NodeKindData::RegExpLiteral(_)
                    | NodeKindData::MetaProperty(_) => return,
                    _ => {
                        self.walk_expr_id(inner_id);
                        return;
                    }
                }
            } else {
                self.walk_member_object(object);
                match prop_kind {
                    NodeKindData::IdentifierReference(_) => {
                        self.order.leaf(prop_id);
                    }
                    NodeKindData::StringLiteral(_)
                    | NodeKindData::NumericLiteral(_)
                    | NodeKindData::BooleanLiteral(_)
                    | NodeKindData::NullLiteral(_)
                    | NodeKindData::ThisExpression(_)
                    | NodeKindData::Super(_)
                    | NodeKindData::BigIntLiteral(_)
                    | NodeKindData::RegExpLiteral(_)
                    | NodeKindData::MetaProperty(_) => {}
                    NodeKindData::PrivateIdentifier(_) => {
                        if self.flag(SCAN_REDUCE_FUNCS) {
                            self.declarations.private_names.push(self.order.tick());
                        }
                    }
                    _ => self.walk_expr_id(prop_id),
                }
                return;
            }
        }
    }

    #[inline]
    fn walk_assignment_inner(
        &mut self,
        assignment: AssignmentExpression,
        unused_from_parent: bool,
    ) {
        let ast = self.ast;
        let left = assignment.left(ast);
        let right = assignment.right(ast);
        match ast.kind_data(left.node_id()) {
            NodeKindData::IdentifierReference(reference) => {
                let ref_id = reference.node_id();
                self.order.leaf(ref_id);
                self.walk_expr_id(right.node_id());
                let unused = if unused_from_parent {
                    true
                } else if self.flag(SCAN_UNUSED_ASSIGNMENTS)
                    && self.unused_assignments.last() == Some(&assignment.node_id())
                {
                    self.unused_assignments.pop();
                    true
                } else {
                    false
                };
                if assignment.operator(ast) == AssignmentOperator::Assign {
                    if self.flag(SCAN_WRITES) {
                        self.declarations
                            .writes
                            .push((ref_id, Write { assignment, unused }));
                    }
                    if self.flag(SCAN_INLINE) {
                        maybe_collect_callable(
                            ast,
                            right,
                            &mut self.declarations.inline_candidates,
                        );
                    }
                }
            }
            NodeKindData::MemberExpression(member) => {
                self.walk_member_expression(member, false);
                self.walk_expr_id(right.node_id());
                let unused = if unused_from_parent {
                    true
                } else if self.flag(SCAN_UNUSED_ASSIGNMENTS)
                    && self.unused_assignments.last() == Some(&assignment.node_id())
                {
                    self.unused_assignments.pop();
                    true
                } else {
                    false
                };
                self.finish_member_assignment(assignment, member, unused);
            }
            _ => {
                self.walk_binding_pattern_id(left.node_id());
                self.walk_expr_id(right.node_id());
                if !unused_from_parent && self.flag(SCAN_UNUSED_ASSIGNMENTS) {
                    let node = assignment.node_id();
                    if self.unused_assignments.last() == Some(&node) {
                        self.unused_assignments.pop();
                    }
                }
            }
        }
    }

    #[inline(never)]
    fn finish_member_assignment(
        &mut self,
        assignment: AssignmentExpression,
        member: MemberExpression,
        unused: bool,
    ) {
        let ast = self.ast;
        let check_prop_write = self.flag(SCAN_PROPERTY_WRITES)
            && unused
            && assignment.operator(ast) == AssignmentOperator::Assign;
        let track_globals = self.flag(SCAN_TRACK_GLOBALS);
        if !check_prop_write && !track_globals {
            return;
        }
        let object = unwrap_parens(ast, member.object(ast));
        let object_id = object.node_id();
        let object_kind = ast.node_kind(object_id);
        if check_prop_write
            && object_kind == NodeKind::IdentifierReference
            && self.is_property_write_candidate(object_id)
            && let Some(key) = super::calls::property_name(ast, member)
            // These keys have special descriptors on functions or their prototypes.
            && !matches!(
                key,
                "__proto__" | "name" | "length" | "prototype" | "caller" | "arguments"
            )
        {
            self.declarations
                .property_writes
                .push((object_id, assignment));
        }
        // `globalThis.Object = a` replaces a global,
        // `globalThis.Object.assign = a` changes one of its properties,
        // and `Object.keys = a` writes a property of the global directly.
        if track_globals {
            self.declarations.unmark_member_global(ast, member);
        }
    }

    #[inline(never)]
    fn finish_non_ident_call(&mut self, call: CallExpression, callee: Expr) {
        let ast = self.ast;
        let node = call.node_id();
        let callee = unwrap_parens(ast, callee);
        let callee_id = callee.node_id();
        match ast.node_kind(callee_id) {
            NodeKind::IdentifierReference => {
                if self.flag(SCAN_NOINLINE) && noinline(ast, ast.span(node)) {
                    self.declarations.noinline.insert(callee_id);
                }
                if self.flag(SCAN_TRACK_GLOBALS) {
                    self.declarations.safe_global_reads.insert(callee_id);
                }
                if self.flag(SCAN_CALLEES) {
                    if !call.optional(ast) {
                        self.declarations.callees.insert(callee_id);
                    }
                    self.declarations.callee_calls.push(CalleeCall {
                        callee: callee_id,
                        call: node,
                        arguments: call.arguments(ast).len() as u32,
                    });
                }
            }
            NodeKind::Function | NodeKind::ArrowFunctionExpression => {
                let declarations = &mut self.declarations;
                if let Some(iife) = parameters::Iife::read(
                    ast,
                    self.semantic,
                    call,
                    callee,
                    &mut declarations.param_symbols,
                ) {
                    declarations.iife_calls.push(iife);
                }
            }
            NodeKind::SequenceExpression => {
                if self.flag(SCAN_CALLEES) && !call.optional(ast) {
                    let mut tail = callee;
                    while let ExprData::SequenceExpression(seq) = ast.expr_data(tail) {
                        let Some(last) = seq.expressions(ast).iter().next_back() else {
                            break;
                        };
                        tail = unwrap_parens(ast, ast.get_node_in_sub_range(last));
                    }
                    let tail_id = tail.node_id();
                    if ast.node_kind(tail_id) == NodeKind::IdentifierReference {
                        self.declarations.sequence_callee_calls.push(CalleeCall {
                            callee: tail_id,
                            call: node,
                            arguments: call.arguments(ast).len() as u32,
                        });
                    }
                }
                if self.flag(SCAN_INLINE) {
                    collect_callable(ast, callee, &mut self.declarations.inline_candidates);
                }
            }
            NodeKind::ConditionalExpression
            | NodeKind::LogicalExpression
            | NodeKind::AssignmentExpression
            | NodeKind::ChainExpression
                if self.flag(SCAN_INLINE) =>
            {
                collect_callable(ast, callee, &mut self.declarations.inline_candidates);
            }
            _ => {}
        }
    }
    fn walk_program(&mut self, program: Program) {
        let ast = self.ast;
        let start = self.order.tick();
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::TopLevel;
        for id in program.body(ast).iter() {
            self.walk_stmt(ast.get_node_in_sub_range(id));
        }
        self.top_level_state = saved;
        self.order.finish(program.node_id(), start);
    }

    fn walk_stmt(&mut self, stmt: Stmt) {
        let ast = self.ast;
        match ast.kind_data(stmt.node_id()) {
            NodeKindData::ExpressionStatement(statement) => {
                let expr = statement.expression(ast);
                let expr_id = expr.node_id();
                match ast.kind_data(expr_id) {
                    NodeKindData::AssignmentExpression(assignment) => {
                        self.walk_assignment_inner(assignment, true);
                    }
                    NodeKindData::CallExpression(call) => {
                        self.walk_call_expression(call);
                        if self.flag(SCAN_PURE) {
                            self.declarations.unused_calls(ast, expr);
                        }
                    }
                    NodeKindData::SequenceExpression(sequence) => {
                        if self.flag(SCAN_UNUSED_ASSIGNMENTS) {
                            self.push_unused(expr);
                        }
                        self.walk_sequence_expression(sequence);
                        if self.flag(SCAN_PURE) {
                            self.declarations.unused_calls(ast, expr);
                        }
                    }
                    NodeKindData::ParenthesizedExpression(paren) => {
                        if self.flag(SCAN_UNUSED_ASSIGNMENTS) {
                            self.push_unused(expr);
                        }
                        self.walk_expr_id(paren.expression(ast).node_id());
                        if self.flag(SCAN_PURE) {
                            self.declarations.unused_calls(ast, expr);
                        }
                    }
                    _ => {
                        self.walk_expr_id(expr_id);
                        if self.flag(SCAN_PURE) {
                            self.declarations.unused_calls(ast, expr);
                        }
                    }
                }
            }
            NodeKindData::VariableDeclaration(decl) => {
                self.walk_variable_declaration(decl);
            }
            NodeKindData::BlockStatement(block) => {
                self.walk_block_statement(block);
            }
            NodeKindData::IfStatement(statement) => {
                let node = statement.node_id();
                let scan_branches = self.flag(SCAN_BRANCHES);
                let start = if scan_branches { self.order.tick() } else { 0 };
                let saved = self.top_level_state;
                if saved == TopLevelState::TopLevel {
                    self.declarations.top_level_ifs.insert(node);
                }
                self.walk_expr_id(statement.test(ast).node_id());
                self.top_level_state = if saved == TopLevelState::None {
                    TopLevelState::None
                } else {
                    TopLevelState::Joinable
                };
                self.walk_stmt(statement.consequent(ast));
                if let Some(alternate) = statement.alternate(ast) {
                    self.walk_stmt(alternate);
                }
                self.top_level_state = saved;
                if scan_branches {
                    self.declarations.branches.push((node, start));
                }
            }
            NodeKindData::ReturnStatement(statement) => {
                if let Some(argument) = statement.argument(ast) {
                    self.walk_expr_id(argument.node_id());
                    if self.flag(SCAN_INLINE) {
                        maybe_collect_callable(
                            ast,
                            argument,
                            &mut self.declarations.inline_candidates,
                        );
                    }
                }
            }
            NodeKindData::Function(function) => {
                self.walk_function(function);
            }
            NodeKindData::ForStatement(statement) => {
                let node = statement.node_id();
                let start = self.order.tick();
                let scan_loops = self.flag(SCAN_LOOPS);
                let loop_idx = if scan_loops {
                    let idx = self.declarations.loops.len();
                    self.declarations.loops.push(Extent { start, end: 0 });
                    idx
                } else {
                    0
                };
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                if let Some(init) = statement.init(ast) {
                    let init_id = init.node_id();
                    if let NodeKindData::VariableDeclaration(decl) = ast.kind_data(init_id) {
                        self.walk_variable_declaration(decl);
                        self.declarations.loop_heads.insert(init_id);
                    } else {
                        self.walk_expr_id(init_id);
                    }
                }
                if let Some(test) = statement.test(ast) {
                    self.walk_expr_id(test.node_id());
                }
                if let Some(update) = statement.update(ast) {
                    self.walk_expr_id(update.node_id());
                }
                self.walk_stmt(statement.body(ast));
                self.top_level_state = saved;
                let extent = self.order.finish(node, start);
                if scan_loops {
                    self.declarations.loops[loop_idx].end = extent.end;
                }
                if self.flag(SCAN_BRANCHES) {
                    self.declarations.branches.push((node, start));
                }
            }
            NodeKindData::ForInStatement(statement) => {
                let node = statement.node_id();
                let start = self.order.tick();
                let scan_loops = self.flag(SCAN_LOOPS);
                let loop_idx = if scan_loops {
                    let idx = self.declarations.loops.len();
                    self.declarations.loops.push(Extent { start, end: 0 });
                    idx
                } else {
                    0
                };
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                let left_id = statement.left(ast).node_id();
                match ast.kind_data(left_id) {
                    NodeKindData::VariableDeclaration(decl) => {
                        self.walk_variable_declaration(decl);
                        self.declarations.loop_heads.insert(left_id);
                    }
                    NodeKindData::IdentifierReference(_) => {
                        self.order.leaf(left_id);
                    }
                    NodeKindData::MemberExpression(member) => {
                        self.walk_member_expression(member, false);
                        if self.flag(SCAN_TRACK_GLOBALS) {
                            self.declarations.unmark_member_global(ast, member);
                        }
                    }
                    _ => {
                        self.walk_binding_pattern_id(left_id);
                    }
                }
                self.walk_expr_id(statement.right(ast).node_id());
                self.walk_stmt(statement.body(ast));
                self.top_level_state = saved;
                let extent = self.order.finish(node, start);
                if scan_loops {
                    self.declarations.loops[loop_idx].end = extent.end;
                }
            }
            NodeKindData::ForOfStatement(statement) => {
                let node = statement.node_id();
                let start = self.order.tick();
                let scan_loops = self.flag(SCAN_LOOPS);
                let loop_idx = if scan_loops {
                    let idx = self.declarations.loops.len();
                    self.declarations.loops.push(Extent { start, end: 0 });
                    idx
                } else {
                    0
                };
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                let left_id = statement.left(ast).node_id();
                match ast.kind_data(left_id) {
                    NodeKindData::VariableDeclaration(decl) => {
                        self.walk_variable_declaration(decl);
                        self.declarations.loop_heads.insert(left_id);
                    }
                    NodeKindData::IdentifierReference(_) => {
                        self.order.leaf(left_id);
                    }
                    NodeKindData::MemberExpression(member) => {
                        self.walk_member_expression(member, false);
                        if self.flag(SCAN_TRACK_GLOBALS) {
                            self.declarations.unmark_member_global(ast, member);
                        }
                    }
                    _ => {
                        self.walk_binding_pattern_id(left_id);
                    }
                }
                self.walk_expr_id(statement.right(ast).node_id());
                self.walk_stmt(statement.body(ast));
                self.top_level_state = saved;
                let extent = self.order.finish(node, start);
                if scan_loops {
                    self.declarations.loops[loop_idx].end = extent.end;
                }
            }
            NodeKindData::WhileStatement(statement) => {
                let scan_loops = self.flag(SCAN_LOOPS);
                let scan_branches = self.flag(SCAN_BRANCHES);
                let need_extent = scan_loops || scan_branches;
                let start = if need_extent { self.order.tick() } else { 0 };
                let loop_idx = if scan_loops {
                    let idx = self.declarations.loops.len();
                    self.declarations.loops.push(Extent { start, end: 0 });
                    idx
                } else {
                    0
                };
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                self.walk_expr_id(statement.test(ast).node_id());
                self.walk_stmt(statement.body(ast));
                self.top_level_state = saved;
                if need_extent {
                    if scan_loops {
                        self.declarations.loops[loop_idx].end = self.order.end();
                    }
                    if scan_branches {
                        self.declarations
                            .branches
                            .push((statement.node_id(), start));
                    }
                }
            }
            NodeKindData::DoWhileStatement(statement) => {
                let scan_loops = self.flag(SCAN_LOOPS);
                let loop_idx = if scan_loops {
                    let start = self.order.tick();
                    let idx = self.declarations.loops.len();
                    self.declarations.loops.push(Extent { start, end: 0 });
                    idx
                } else {
                    0
                };
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                self.walk_stmt(statement.body(ast));
                self.walk_expr_id(statement.test(ast).node_id());
                self.top_level_state = saved;
                if scan_loops {
                    self.declarations.loops[loop_idx].end = self.order.end();
                }
            }
            NodeKindData::SwitchStatement(statement) => {
                let start = self.order.tick();
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                self.walk_expr_id(statement.discriminant(ast).node_id());
                let scan_return_guards = self.flag(SCAN_RETURN_GUARDS);
                let scan_stmt_lists = self.flag(SCAN_STATEMENT_LISTS);
                for id in statement.cases(ast).iter() {
                    let case = ast.get_node_in_sub_range(id);
                    let consequent = case.consequent(ast);
                    if (scan_return_guards && !consequent.is_empty())
                        || (scan_stmt_lists && consequent.len() >= 2)
                    {
                        self.declarations.statement_lists.push(StatementListInfo {
                            list: consequent,
                            function_body: false,
                            async_generator: self.async_generator,
                        });
                    }
                    if let Some(test) = case.test(ast) {
                        self.walk_expr_id(test.node_id());
                    }
                    for stmt_id in consequent.iter() {
                        self.walk_stmt(ast.get_node_in_sub_range(stmt_id));
                    }
                }
                self.top_level_state = saved;
                self.order.finish(statement.node_id(), start);
            }
            NodeKindData::TryStatement(statement) => {
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                self.walk_block_statement(statement.block(ast));
                if let Some(handler) = statement.handler(ast) {
                    self.walk_catch_clause(handler);
                }
                if let Some(finalizer) = statement.finalizer(ast) {
                    self.walk_block_statement(finalizer);
                }
                self.top_level_state = saved;
            }
            NodeKindData::ThrowStatement(statement) => {
                self.walk_expr_id(statement.argument(ast).node_id());
            }
            NodeKindData::LabeledStatement(statement) => {
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                self.walk_stmt(statement.body(ast));
                self.top_level_state = saved;
            }
            NodeKindData::WithStatement(statement) => {
                let start = self.order.tick();
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                self.walk_expr_id(statement.object(ast).node_id());
                self.walk_stmt(statement.body(ast));
                self.top_level_state = saved;
                self.order.finish(statement.node_id(), start);
            }
            NodeKindData::Class(class) => {
                self.walk_class(class);
            }
            NodeKindData::ImportDeclaration(decl) => {
                for id in decl.specifiers(ast).iter() {
                    let spec = ast.get_node_in_sub_range(id);
                    let local = match ast.import_declaration_specifier_data(spec) {
                        ImportDeclarationSpecifierData::ImportSpecifier(spec) => spec.local(ast),
                        ImportDeclarationSpecifierData::ImportDefaultSpecifier(spec) => {
                            spec.local(ast)
                        }
                        ImportDeclarationSpecifierData::ImportNamespaceSpecifier(spec) => {
                            spec.local(ast)
                        }
                    };
                    self.order.leaf(local.node_id());
                }
            }
            NodeKindData::ExportNamedDeclaration(decl) => {
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                if let Some(inner) = decl.declaration(ast) {
                    self.walk_decl(inner);
                }
                for id in decl.specifiers(ast).iter() {
                    let spec = ast.get_node_in_sub_range(id);
                    if let Some(local) = spec.local(ast).as_identifier_name(ast) {
                        self.order.leaf(local.node_id());
                    }
                }
                self.top_level_state = saved;
            }
            NodeKindData::ExportDefaultDeclaration(decl) => {
                let start = self.order.tick();
                let saved = self.top_level_state;
                self.top_level_state = TopLevelState::None;
                let inner = decl.declaration(ast);
                match ast.kind_data(inner.node_id()) {
                    NodeKindData::Function(function) => self.walk_function(function),
                    NodeKindData::Class(class) => self.walk_class(class),
                    NodeKindData::TsFunction(_) | NodeKindData::TsInterfaceDeclaration(_) => {
                        self.walk_export_default_fallback(inner);
                    }
                    _ => self.walk_expr_id(inner.node_id()),
                }
                self.top_level_state = saved;
                self.order.finish(decl.node_id(), start);
            }
            NodeKindData::BreakStatement(_)
            | NodeKindData::ContinueStatement(_)
            | NodeKindData::EmptyStatement(_)
            | NodeKindData::DebuggerStatement(_)
            | NodeKindData::ExportAllDeclaration(_)
            | NodeKindData::TsTypeAliasDeclaration(_)
            | NodeKindData::TsInterfaceDeclaration(_)
            | NodeKindData::TsGlobalDeclaration(_)
            | NodeKindData::TsNamespaceExportDeclaration(_) => {}
            _ => {
                self.walk_stmt_fallback(stmt);
            }
        }
    }

    #[inline]
    fn walk_decl(&mut self, decl: Decl) {
        let ast = self.ast;
        match ast.kind_data(decl.node_id()) {
            NodeKindData::VariableDeclaration(decl) => self.walk_variable_declaration(decl),
            NodeKindData::Function(function) => self.walk_function(function),
            NodeKindData::Class(class) => self.walk_class(class),
            NodeKindData::TsTypeAliasDeclaration(_)
            | NodeKindData::TsInterfaceDeclaration(_)
            | NodeKindData::TsGlobalDeclaration(_) => {}
            _ => self.walk_decl_fallback(decl),
        }
    }

    #[inline]
    fn walk_function_body(&mut self, body: FunctionBody) {
        let ast = self.ast;
        let start = self.order.tick();
        let stmts = body.body(ast);
        if (self.flag(SCAN_RETURN_GUARDS) && !stmts.is_empty())
            || (self.flag(SCAN_STATEMENT_LISTS) && stmts.len() >= 2)
        {
            self.declarations.statement_lists.push(StatementListInfo {
                list: stmts,
                function_body: true,
                async_generator: self.async_generator,
            });
        }
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::TopLevel;
        for id in stmts.iter() {
            self.walk_stmt(ast.get_node_in_sub_range(id));
        }
        self.top_level_state = saved;
        self.order.finish(body.node_id(), start);
    }

    #[inline]
    fn walk_block_statement(&mut self, block: BlockStatement) {
        let ast = self.ast;
        let start = self.order.tick();
        let body = block.body(ast);
        if (self.flag(SCAN_RETURN_GUARDS) && !body.is_empty())
            || (self.flag(SCAN_STATEMENT_LISTS) && body.len() >= 2)
        {
            self.declarations.statement_lists.push(StatementListInfo {
                list: body,
                function_body: false,
                async_generator: self.async_generator,
            });
        }
        for id in body.iter() {
            self.walk_stmt(ast.get_node_in_sub_range(id));
        }
        self.order.finish(block.node_id(), start);
    }

    fn walk_static_block(&mut self, block: StaticBlock) {
        let ast = self.ast;
        let start = self.order.tick();
        let body = block.body(ast);
        if self.flag(SCAN_STATEMENT_LISTS) && body.len() >= 2 {
            self.declarations.statement_lists.push(StatementListInfo {
                list: body,
                function_body: false,
                async_generator: false,
            });
        }
        let saved = self.top_level_state;
        let saved_async_gen = self.async_generator;
        self.top_level_state = TopLevelState::None;
        self.async_generator = false;
        for id in body.iter() {
            self.walk_stmt(ast.get_node_in_sub_range(id));
        }
        self.top_level_state = saved;
        self.async_generator = saved_async_gen;
        self.order.finish(block.node_id(), start);
    }

    fn walk_catch_clause(&mut self, catch: CatchClause) {
        let ast = self.ast;
        let start = self.order.tick();
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        if let Some(param) = catch.param(ast) {
            let param_id = param.node_id();
            if ast.node_kind(param_id) == NodeKind::BindingIdentifier {
                self.order.leaf(param_id);
            } else {
                let param_start = self.order.tick();
                self.walk_binding_pattern_id(param_id);
                self.order.finish(param_id, param_start);
            }
        }
        self.walk_block_statement(catch.body(ast));
        self.top_level_state = saved;
        self.order.finish(catch.node_id(), start);
    }

    #[inline]
    fn walk_formal_parameters(&mut self, params: FormalParameters) -> Extent {
        let ast = self.ast;
        let start = self.order.tick();
        let items = params.items(ast);
        let rest = params.rest(ast);
        if !items.is_empty() {
            for id in items.iter() {
                let item = ast.get_node_in_sub_range(id);
                let parameter = match ast.formal_parameter_item_data(item) {
                    FormalParameterItemData::FormalParameter(parameter) => parameter,
                    FormalParameterItemData::TsParameterProperty(property) => {
                        let decorators = property.decorators(ast);
                        if !decorators.is_empty() {
                            for decorator in decorators.iter() {
                                self.walk_decorator(ast.get_node_in_sub_range(decorator));
                            }
                        }
                        property.parameter(ast)
                    }
                };
                self.walk_formal_parameter(parameter);
            }
        }
        if let Some(rest) = rest {
            let decorators = rest.decorators(ast);
            if !decorators.is_empty() {
                for decorator in decorators.iter() {
                    self.walk_decorator(ast.get_node_in_sub_range(decorator));
                }
            }
            let arg_id = rest.argument(ast).node_id();
            if ast.node_kind(arg_id) == NodeKind::BindingIdentifier {
                self.order.leaf(arg_id);
            } else {
                self.walk_binding_pattern_id(arg_id);
            }
        }
        self.order.finish(params.node_id(), start)
    }

    #[inline]
    fn walk_formal_parameter(&mut self, parameter: FormalParameter) {
        let ast = self.ast;
        let decorators = parameter.decorators(ast);
        if !decorators.is_empty() {
            for decorator in decorators.iter() {
                self.walk_decorator(ast.get_node_in_sub_range(decorator));
            }
        }
        let pattern_id = parameter.pattern(ast).node_id();
        if ast.node_kind(pattern_id) == NodeKind::BindingIdentifier {
            self.order.leaf(pattern_id);
        } else {
            self.walk_binding_pattern_id(pattern_id);
        }
        if let Some(initializer) = parameter.initializer(ast) {
            self.walk_expr_id(initializer.node_id());
        }
    }

    fn walk_function(&mut self, function: Function) {
        let ast = self.ast;
        let start = self.order.tick();
        let saved = self.top_level_state;
        let saved_async_gen = self.async_generator;
        let saved_fn = self.enclosing_fn;
        self.top_level_state = TopLevelState::None;
        self.async_generator = function.r#async(ast) && function.generator(ast);
        self.enclosing_fn = Some(function.node_id());
        let id = function.id(ast);
        let params = function.params(ast);
        // The walk reads the parameters next, so they are read here first.
        let declared = (function.function_type(ast) == FunctionType::FunctionDeclaration)
            .then_some(id)
            .flatten()
            .map(|binding| {
                let symbols = &mut self.declarations.param_symbols;
                let params = parameters::ParamList::read(ast, self.semantic, params, symbols);
                (binding.node_id(), params)
            });
        if let Some(binding) = id {
            self.order.leaf(binding.node_id());
        }
        let params_extent = self.walk_formal_parameters(params);
        self.walk_function_body(function.body(ast));
        self.top_level_state = saved;
        self.async_generator = saved_async_gen;
        self.enclosing_fn = saved_fn;
        self.record_parameters_end(function.node_id(), params_extent, false);
        if let Some((binding, params)) = declared {
            self.declarations.record_function(
                self.semantic.symbol_of(binding),
                binding,
                function,
                params,
            );
        }
        self.order.finish(function.node_id(), start);
    }

    fn walk_arrow_function_expression(&mut self, arrow: ArrowFunctionExpression) {
        let ast = self.ast;
        let start = self.order.tick();
        let saved = self.top_level_state;
        let saved_async_gen = self.async_generator;
        let saved_fn = self.enclosing_fn;
        self.top_level_state = TopLevelState::None;
        self.async_generator = false;
        self.enclosing_fn = Some(arrow.node_id());
        let params_extent = self.walk_formal_parameters(arrow.params(ast));
        let expr_body = match ast.arrow_function_body_data(arrow.body(ast)) {
            ArrowFunctionBodyData::FunctionBody(body) => {
                self.walk_function_body(body);
                None
            }
            ArrowFunctionBodyData::Expr(expr) => {
                self.walk_expr_id(expr.node_id());
                Some(expr)
            }
        };
        self.top_level_state = saved;
        self.async_generator = saved_async_gen;
        self.enclosing_fn = saved_fn;
        self.record_parameters_end(arrow.node_id(), params_extent, expr_body.is_some());
        if self.flag(SCAN_INLINE)
            && let Some(expr) = expr_body
        {
            maybe_collect_callable(ast, expr, &mut self.declarations.inline_candidates);
        }
        self.order.finish(arrow.node_id(), start);
    }

    fn walk_class(&mut self, class: Class) {
        let ast = self.ast;
        let start = self.order.tick();
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        let decorators = class.decorators(ast);
        if !decorators.is_empty() {
            for decorator in decorators.iter() {
                self.walk_decorator(ast.get_node_in_sub_range(decorator));
            }
        }
        let id = class.id(ast);
        if let Some(binding) = id {
            self.order.leaf(binding.node_id());
        }
        if let Some(super_class) = class.super_class(ast) {
            self.walk_expr_id(super_class.node_id());
        }
        self.walk_class_body(class.body(ast));
        self.top_level_state = saved;
        if class.class_type(ast) == ClassType::ClassDeclaration
            && let Some(binding) = id
        {
            let binding_id = binding.node_id();
            self.declarations
                .record_class(self.semantic.symbol_of(binding_id), binding_id, class);
        }
        self.order.finish(class.node_id(), start);
    }

    fn walk_class_body(&mut self, body: ClassBody) {
        let ast = self.ast;
        let start = self.order.tick();
        for id in body.body(ast).iter() {
            let element = ast.get_node_in_sub_range(id);
            match ast.class_element_data(element) {
                ClassElementData::MethodDefinition(method) => {
                    let decorators = method.decorators(ast);
                    if !decorators.is_empty() {
                        for decorator in decorators.iter() {
                            self.walk_decorator(ast.get_node_in_sub_range(decorator));
                        }
                    }
                    let key_id = method.key(ast).node_id();
                    if method.computed(ast) {
                        self.walk_expr_id(key_id);
                    } else if self.flag(SCAN_REDUCE_FUNCS)
                        && ast.node_kind(key_id) == NodeKind::PrivateIdentifier
                    {
                        self.declarations.private_names.push(self.order.tick());
                    }
                    self.walk_function(method.value(ast));
                }
                ClassElementData::PropertyDefinition(prop) => {
                    let decorators = prop.decorators(ast);
                    if !decorators.is_empty() {
                        for decorator in decorators.iter() {
                            self.walk_decorator(ast.get_node_in_sub_range(decorator));
                        }
                    }
                    let key_id = prop.key(ast).node_id();
                    if prop.computed(ast) {
                        self.walk_expr_id(key_id);
                    } else if self.flag(SCAN_REDUCE_FUNCS)
                        && ast.node_kind(key_id) == NodeKind::PrivateIdentifier
                    {
                        self.declarations.private_names.push(self.order.tick());
                    }
                    if let Some(value) = prop.value(ast) {
                        self.walk_expr_id(value.node_id());
                    }
                }
                ClassElementData::StaticBlock(block) => {
                    self.walk_static_block(block);
                }
                ClassElementData::TsMethodDefinition(method) => {
                    self.walk_ts_method_definition_fallback(method);
                }
                ClassElementData::TsIndexSignature(_) => {}
            }
        }
        self.order.finish(body.node_id(), start);
    }

    #[cold]
    fn walk_decorator(&mut self, decorator: Decorator) {
        let start = self.order.tick();
        self.walk_expr_id(decorator.expression(self.ast).node_id());
        self.order.finish(decorator.node_id(), start);
    }

    #[inline(never)]
    fn walk_variable_declaration(&mut self, declaration: VariableDeclaration) {
        let ast = self.ast;
        let kind = declaration.kind(ast);
        if kind == VariableKind::Var {
            match self.top_level_state {
                TopLevelState::TopLevel => {
                    self.declarations.top_level.insert(declaration.node_id());
                }
                TopLevelState::Joinable => {
                    self.declarations.joinable.insert(declaration.node_id());
                }
                TopLevelState::None => {}
            }
        }
        let collect_inline = self.flag(SCAN_INLINE);
        for id in declaration.declarators(ast).iter() {
            let declarator = ast.get_node_in_sub_range(id);
            let pattern = declarator.id(ast);
            let init = declarator.init(ast);
            let start = self.order.tick();
            let pattern_id = pattern.node_id();
            let simple_binding = if ast.node_kind(pattern_id) == NodeKind::BindingIdentifier {
                self.order.leaf(pattern_id);
                Some(pattern_id)
            } else {
                self.walk_binding_pattern_id(pattern_id);
                None
            };
            if let Some(init) = init {
                self.walk_expr_id(init.node_id());
            }
            let extent = Extent {
                start,
                end: self.order.end(),
            };
            let mut is_function_init = false;
            if let Some(init) = init {
                let unwrapped = unwrap_parens(ast, init);
                match ast.expr_data(unwrapped) {
                    ExprData::CallExpression(call) if collect_inline => {
                        let callee = unwrap_parens(ast, call.callee(ast));
                        if matches!(
                            ast.node_kind(callee.node_id()),
                            NodeKind::Function | NodeKind::ArrowFunctionExpression
                        ) {
                            self.declarations.iife_inits.push(call);
                        }
                    }
                    ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => {
                        is_function_init = true;
                    }
                    _ => {}
                }
            }
            if let Some(binding_id) = simple_binding {
                let entry = Declarator {
                    node: declarator,
                    holder: declaration,
                    init,
                    kind,
                    extent,
                };
                self.declarations.record_declarator(
                    self.semantic.symbol_of(binding_id),
                    binding_id,
                    entry,
                    is_function_init,
                );
            }
        }
    }

    #[inline]
    fn walk_sequence_expression(&mut self, sequence: SequenceExpression) {
        let ast = self.ast;
        let exprs = sequence.expressions(ast);
        if self.flag(SCAN_UNUSED_ASSIGNMENTS) {
            let mut items = exprs.iter();
            items.next_back();
            while let Some(id) = items.next_back() {
                self.push_unused(ast.get_node_in_sub_range(id));
            }
        }
        for id in exprs.iter() {
            self.walk_expr_id(ast.get_node_in_sub_range(id).node_id());
        }
    }

    #[inline]
    fn walk_arguments(&mut self, args: SubRange<Argument>) {
        let ast = self.ast;
        for id in args.iter() {
            self.walk_expr_id(ast.get_node_in_sub_range(id).node_id());
        }
    }

    #[inline]
    fn walk_call_expression(&mut self, call: CallExpression) {
        let ast = self.ast;
        let callee = call.callee(ast);
        let callee_id = callee.node_id();
        let args = call.arguments(ast);
        match ast.kind_data(callee_id) {
            NodeKindData::IdentifierReference(_) => {
                self.order.leaf(callee_id);
                if !args.is_empty() {
                    self.walk_arguments(args);
                }
                let node = call.node_id();
                if self.flag(SCAN_NOINLINE) && noinline(ast, ast.span(node)) {
                    self.declarations.noinline.insert(callee_id);
                }
                if self.flag(SCAN_TRACK_GLOBALS) {
                    self.declarations.safe_global_reads.insert(callee_id);
                }
                if self.flag(SCAN_CALLEES) {
                    if !call.optional(ast) {
                        self.declarations.callees.insert(callee_id);
                    }
                    self.declarations.callee_calls.push(CalleeCall {
                        callee: callee_id,
                        call: node,
                        arguments: args.len() as u32,
                    });
                }
            }
            NodeKindData::MemberExpression(member) => {
                self.walk_member_expression(member, false);
                if !args.is_empty() {
                    self.walk_arguments(args);
                }
            }
            _ => {
                self.walk_expr_id(callee_id);
                if !args.is_empty() {
                    self.walk_arguments(args);
                }
                self.finish_non_ident_call(call, callee);
            }
        }
    }

    #[inline]
    fn walk_conditional_expression(&mut self, expr: ConditionalExpression) {
        let ast = self.ast;
        let scan_branches = self.flag(SCAN_BRANCHES);
        let start = if scan_branches { self.order.tick() } else { 0 };
        self.walk_expr_id(expr.test(ast).node_id());
        self.walk_expr_id(expr.consequent(ast).node_id());
        self.walk_expr_id(expr.alternate(ast).node_id());
        if self.flag(SCAN_CONDITIONALS) {
            self.declarations.branches.push((expr.node_id(), start));
        }
    }

    #[inline]
    fn walk_logical_expression(&mut self, expr: LogicalExpression) {
        let ast = self.ast;
        if self.flag(SCAN_BRANCHES) {
            let start = self.order.tick();
            self.walk_expr_id(expr.left(ast).node_id());
            self.walk_expr_id(expr.right(ast).node_id());
            self.declarations.branches.push((expr.node_id(), start));
        } else {
            self.walk_expr_id(expr.left(ast).node_id());
            self.walk_expr_id(expr.right(ast).node_id());
        }
    }

    fn walk_expr_id(&mut self, mut node_id: NodeId) {
        let ast = self.ast;
        loop {
            match ast.kind_data(node_id) {
                NodeKindData::IdentifierReference(_) => {
                    self.order.leaf(node_id);
                    return;
                }
                NodeKindData::StringLiteral(_)
                | NodeKindData::NumericLiteral(_)
                | NodeKindData::BooleanLiteral(_)
                | NodeKindData::NullLiteral(_)
                | NodeKindData::ThisExpression(_)
                | NodeKindData::Super(_)
                | NodeKindData::BigIntLiteral(_)
                | NodeKindData::RegExpLiteral(_)
                | NodeKindData::MetaProperty(_) => return,
                NodeKindData::MemberExpression(member) => {
                    self.walk_member_expression(member, false);
                    return;
                }
                NodeKindData::CallExpression(call) => {
                    self.walk_call_expression(call);
                    return;
                }
                NodeKindData::BinaryExpression(binary) => {
                    self.walk_safe_global_expr(binary.left(ast));
                    let right = unwrap_parens(ast, binary.right(ast));
                    let right_id = right.node_id();
                    match ast.kind_data(right_id) {
                        NodeKindData::IdentifierReference(_) => {
                            self.order.leaf(right_id);
                            if self.flag(SCAN_TRACK_GLOBALS) {
                                self.declarations.safe_global_reads.insert(right_id);
                            }
                            return;
                        }
                        NodeKindData::NumericLiteral(_)
                        | NodeKindData::StringLiteral(_)
                        | NodeKindData::BooleanLiteral(_)
                        | NodeKindData::NullLiteral(_)
                        | NodeKindData::ThisExpression(_)
                        | NodeKindData::Super(_)
                        | NodeKindData::BigIntLiteral(_)
                        | NodeKindData::RegExpLiteral(_)
                        | NodeKindData::MetaProperty(_) => return,
                        _ => {
                            node_id = right_id;
                        }
                    }
                }
                NodeKindData::LogicalExpression(logical) => {
                    if self.flag(SCAN_BRANCHES) {
                        let start = self.order.tick();
                        self.walk_expr_id(logical.left(ast).node_id());
                        self.walk_expr_id(logical.right(ast).node_id());
                        self.declarations.branches.push((logical.node_id(), start));
                        return;
                    }
                    self.walk_expr_id(logical.left(ast).node_id());
                    node_id = logical.right(ast).node_id();
                }
                NodeKindData::AssignmentExpression(assignment) => {
                    self.walk_assignment_inner(assignment, false);
                    return;
                }
                NodeKindData::UnaryExpression(unary) => {
                    let argument = unary.argument(ast);
                    match unary.operator(ast) {
                        UnaryOperator::Delete => {
                            self.walk_expr_id(argument.node_id());
                            let argument = unwrap_parens(ast, argument);
                            if self.flag(SCAN_REDUCE_FUNCS) {
                                self.declarations.deleted.insert(argument.node_id());
                            }
                            if self.flag(SCAN_TRACK_GLOBALS)
                                && let ExprData::MemberExpression(member) = ast.expr_data(argument)
                            {
                                self.declarations.unmark_member_global(ast, member);
                            }
                            return;
                        }
                        UnaryOperator::Typeof => {
                            self.walk_safe_global_expr(argument);
                            if self.flag(SCAN_TYPEOFS)
                                && let Some(enclosing_fn) = self.enclosing_fn
                            {
                                self.declarations.record_typeof_fn(enclosing_fn);
                            }
                            return;
                        }
                        _ => {
                            node_id = argument.node_id();
                        }
                    }
                }
                NodeKindData::UpdateExpression(update) => {
                    let arg_id = update.argument(ast).node_id();
                    match ast.kind_data(arg_id) {
                        NodeKindData::IdentifierReference(_) => {
                            self.order.leaf(arg_id);
                        }
                        NodeKindData::MemberExpression(member) => {
                            self.walk_member_expression(member, false);
                            if self.flag(SCAN_TRACK_GLOBALS) {
                                self.declarations.unmark_member_global(ast, member);
                            }
                        }
                        _ => self.walk_expr_id(arg_id),
                    }
                    return;
                }
                NodeKindData::ConditionalExpression(cond) => {
                    self.walk_conditional_expression(cond);
                    return;
                }
                NodeKindData::ParenthesizedExpression(paren) => {
                    node_id = paren.expression(ast).node_id();
                }
                NodeKindData::ChainExpression(chain) => {
                    node_id = chain.expression(ast).node_id();
                }
                NodeKindData::SpreadElement(spread) => {
                    node_id = spread.argument(ast).node_id();
                }
                NodeKindData::ArrayExpression(arr) => {
                    for id in arr.elements(ast).iter() {
                        if let Some(elem) = ast.get_node_in_sub_range(id) {
                            self.walk_expr_id(elem.node_id());
                        }
                    }
                    return;
                }
                NodeKindData::ObjectExpression(obj) => {
                    for id in obj.properties(ast).iter() {
                        let prop = ast.get_node_in_sub_range(id);
                        match ast.object_property_kind_data(prop) {
                            ObjectPropertyKindData::ObjectProperty(prop) => {
                                if prop.computed(ast) {
                                    self.walk_expr_id(prop.key(ast).node_id());
                                }
                                self.walk_expr_id(prop.value(ast).node_id());
                            }
                            ObjectPropertyKindData::SpreadElement(spread) => {
                                self.walk_expr_id(spread.argument(ast).node_id());
                            }
                        }
                    }
                    return;
                }
                NodeKindData::NewExpression(new_expr) => {
                    self.walk_safe_global_expr(new_expr.callee(ast));
                    let args = new_expr.arguments(ast);
                    if !args.is_empty() {
                        self.walk_arguments(args);
                    }
                    return;
                }
                NodeKindData::SequenceExpression(seq) => {
                    self.walk_sequence_expression(seq);
                    return;
                }
                NodeKindData::TemplateLiteral(tpl) => {
                    for id in tpl.expressions(ast).iter() {
                        self.walk_expr_id(ast.get_node_in_sub_range(id).node_id());
                    }
                    return;
                }
                NodeKindData::TaggedTemplateExpression(tagged) => {
                    self.walk_expr_id(tagged.tag(ast).node_id());
                    for id in tagged.quasi(ast).expressions(ast).iter() {
                        self.walk_expr_id(ast.get_node_in_sub_range(id).node_id());
                    }
                    return;
                }
                NodeKindData::ArrowFunctionExpression(arrow) => {
                    self.walk_arrow_function_expression(arrow);
                    return;
                }
                NodeKindData::Function(func) => {
                    self.walk_function(func);
                    return;
                }
                NodeKindData::Class(class) => {
                    self.walk_class(class);
                    return;
                }
                NodeKindData::AwaitExpression(expr) => {
                    node_id = expr.argument(ast).node_id();
                }
                NodeKindData::YieldExpression(expr) => {
                    let Some(arg) = expr.argument(ast) else {
                        return;
                    };
                    node_id = arg.node_id();
                }
                NodeKindData::ImportExpression(imp) => {
                    if let Some(options) = imp.options(ast) {
                        self.walk_expr_id(imp.source(ast).node_id());
                        node_id = options.node_id();
                    } else {
                        node_id = imp.source(ast).node_id();
                    }
                }
                NodeKindData::PrivateIdentifier(_) => {
                    if self.flag(SCAN_REDUCE_FUNCS) {
                        self.declarations.private_names.push(self.order.tick());
                    }
                    return;
                }
                _ => {
                    self.walk_expr_fallback(node_id);
                    return;
                }
            }
        }
    }

    fn walk_binding_pattern_id(&mut self, mut node_id: NodeId) {
        let ast = self.ast;
        loop {
            match ast.kind_data(node_id) {
                NodeKindData::BindingIdentifier(_) | NodeKindData::IdentifierReference(_) => {
                    self.order.leaf(node_id);
                    return;
                }
                NodeKindData::MemberExpression(member) => {
                    self.walk_member_expression(member, false);
                    return;
                }
                NodeKindData::AssignmentPattern(pattern) => {
                    self.walk_assignment_pattern(pattern);
                    return;
                }
                NodeKindData::BindingRestElement(rest) => {
                    self.walk_binding_rest_element(rest);
                    return;
                }
                NodeKindData::ArrayPattern(array) => {
                    self.walk_array_pattern(array);
                    return;
                }
                NodeKindData::ObjectPattern(object) => {
                    for id in object.properties(ast).iter() {
                        self.walk_binding_property(ast.get_node_in_sub_range(id));
                    }
                    if let Some(rest) = object.rest(ast) {
                        node_id = rest.node_id();
                    } else {
                        return;
                    }
                }
                NodeKindData::BindingProperty(property) => {
                    self.walk_binding_property(property);
                    return;
                }
                _ => {
                    self.walk_expr_id(node_id);
                    return;
                }
            }
        }
    }

    #[inline]
    fn walk_array_pattern(&mut self, array: ArrayPattern) {
        let ast = self.ast;
        let track_globals = self.flag(SCAN_TRACK_GLOBALS);
        for id in array.elements(ast).iter() {
            if let Some(element) = ast.get_node_in_sub_range(id) {
                self.walk_binding_pattern_id(element.node_id());
                if track_globals {
                    self.declarations
                        .unmark_binding_pattern_member_global(ast, element);
                }
            }
        }
        if let Some(rest) = array.rest(ast) {
            self.walk_binding_rest_element(rest);
        }
    }

    #[inline]
    fn walk_assignment_pattern(&mut self, pattern: AssignmentPattern) {
        let ast = self.ast;
        let left = pattern.left(ast);
        let right = pattern.right(ast);
        self.walk_binding_pattern_id(left.node_id());
        self.walk_expr_id(right.node_id());
        if self.flag(SCAN_TRACK_GLOBALS) {
            self.declarations
                .unmark_binding_pattern_member_global(ast, left);
            self.declarations.unmark_expr_member_global(ast, right);
        }
    }

    #[inline]
    fn walk_binding_rest_element(&mut self, rest: BindingRestElement) {
        let ast = self.ast;
        let arg = rest.argument(ast);
        self.walk_binding_pattern_id(arg.node_id());
        if self.flag(SCAN_TRACK_GLOBALS) {
            self.declarations
                .unmark_binding_pattern_member_global(ast, arg);
        }
    }

    #[inline]
    fn walk_binding_property(&mut self, property: BindingProperty) {
        let ast = self.ast;
        let key = property.key(ast);
        let computed = property.computed(ast);
        if computed {
            self.walk_expr_id(key.node_id());
        }
        let value = property.value(ast);
        self.walk_binding_pattern_id(value.node_id());
        if self.flag(SCAN_TRACK_GLOBALS) {
            if computed && let PropertyKeyData::Expr(expr) = ast.property_key_data(key) {
                self.declarations.unmark_expr_member_global(ast, expr);
            }
            self.declarations
                .unmark_binding_pattern_member_global(ast, value);
        }
    }

    #[cold]
    #[inline(never)]
    fn walk_stmt_fallback(&mut self, stmt: Stmt) {
        stmt.visit_children_with(self);
    }

    #[cold]
    #[inline(never)]
    fn walk_decl_fallback(&mut self, decl: Decl) {
        decl.visit_children_with(self);
    }

    #[cold]
    #[inline(never)]
    fn walk_export_default_fallback(&mut self, decl: ExportDefaultDeclarationKind) {
        decl.visit_children_with(self);
    }

    #[cold]
    #[inline(never)]
    fn walk_ts_method_definition_fallback(&mut self, method: TsMethodDefinition) {
        method.visit_children_with(self);
    }

    #[cold]
    #[inline(never)]
    fn walk_expr_fallback(&mut self, node_id: NodeId) {
        match self.ast.kind_data(node_id) {
            NodeKindData::JsxElement(el) => el.visit_children_with(self),
            NodeKindData::JsxFragment(fr) => fr.visit_children_with(self),
            NodeKindData::TsAsExpression(node) => node.visit_children_with(self),
            NodeKindData::TsSatisfiesExpression(node) => node.visit_children_with(self),
            NodeKindData::TsTypeAssertion(node) => node.visit_children_with(self),
            NodeKindData::TsNonNullExpression(node) => node.visit_children_with(self),
            NodeKindData::TsInstantiationExpression(node) => node.visit_children_with(self),
            _ => {}
        }
    }
}

impl<'a> Visit<'a> for Scan<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    #[inline]
    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    #[inline]
    fn visit_stmt(&mut self, node: Stmt) {
        self.walk_stmt(node);
    }

    #[inline]
    fn visit_expr(&mut self, node: Expr) {
        self.walk_expr_id(node.node_id());
    }

    #[inline]
    fn visit_binding_pattern(&mut self, node: BindingPattern) {
        self.walk_binding_pattern_id(node.node_id());
    }

    #[inline]
    fn visit_assignment_target(&mut self, node: AssignmentTarget) {
        self.walk_binding_pattern_id(node.node_id());
    }

    #[inline]
    fn visit_simple_assignment_target(&mut self, node: SimpleAssignmentTarget) {
        self.walk_binding_pattern_id(node.node_id());
    }

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        self.order.leaf(node.node_id());
    }

    #[inline]
    fn visit_binding_identifier(&mut self, node: BindingIdentifier) {
        self.order.leaf(node.node_id());
    }

    #[inline]
    fn visit_jsx_identifier(&mut self, node: JsxIdentifier) {
        self.order.leaf(node.node_id());
    }

    fn visit_export_specifier(&mut self, node: ExportSpecifier) {
        if let Some(local) = node.local(self.ast).as_identifier_name(self.ast) {
            self.order.leaf(local.node_id());
        }
    }

    fn visit_private_identifier(&mut self, _node: PrivateIdentifier) {
        if self.flag(SCAN_REDUCE_FUNCS) {
            self.declarations.private_names.push(self.order.tick());
        }
    }

    fn visit_formal_parameters(&mut self, params: FormalParameters) {
        let _ = self.walk_formal_parameters(params);
    }

    fn visit_formal_parameter(&mut self, param: FormalParameter) {
        self.walk_formal_parameter(param);
    }

    fn visit_decorator(&mut self, decorator: Decorator) {
        self.walk_decorator(decorator);
    }

    fn visit_function(&mut self, function: Function) {
        self.walk_function(function);
    }

    fn visit_class(&mut self, class: Class) {
        self.walk_class(class);
    }

    fn visit_block_statement(&mut self, block: BlockStatement) {
        self.walk_block_statement(block);
    }

    fn visit_variable_declaration(&mut self, declaration: VariableDeclaration) {
        self.walk_variable_declaration(declaration);
    }

    fn visit_logical_expression(&mut self, expr: LogicalExpression) {
        self.walk_logical_expression(expr);
    }
}

/// The declarator of a binding, with the parts that the analysis reads,
/// read once when the program tree is scanned. Declarators that are not in
/// the tree are not recorded.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Declarator {
    pub(super) node: VariableDeclarator,
    /// The declaration that holds the declarator.
    pub(super) holder: VariableDeclaration,
    pub(super) init: Option<Expr>,
    /// The kind of the declaration.
    pub(super) kind: VariableKind,
    pub(super) extent: Extent,
}

/// Collects function expressions and arrow functions that `expr` can evaluate
/// to after expression simplifications (`Parens`, `Conditional`, `Logical`,
/// `Sequence`, dropped `Assignment`, `Chain`).
pub(super) fn collect_callable(ast: &Ast<'_>, mut expr: Expr, out: &mut Vec<NodeId>) {
    loop {
        match ast.expr_data(expr) {
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => {
                out.push(expr.node_id());
                return;
            }
            ExprData::ParenthesizedExpression(parenthesized) => {
                expr = parenthesized.expression(ast);
            }
            ExprData::ConditionalExpression(conditional) => {
                collect_callable(ast, conditional.consequent(ast), out);
                expr = conditional.alternate(ast);
            }
            ExprData::LogicalExpression(logical) => {
                collect_callable(ast, logical.left(ast), out);
                expr = logical.right(ast);
            }
            ExprData::SequenceExpression(sequence) => {
                let Some(id) = sequence.expressions(ast).iter().next_back() else {
                    return;
                };
                expr = ast.get_node_in_sub_range(id);
            }
            ExprData::AssignmentExpression(assignment) => {
                expr = assignment.right(ast);
            }
            ExprData::ChainExpression(chain) => {
                expr = chain.expression(ast);
            }
            _ => return,
        }
    }
}

/// Records `value` for `key`, or `None` when another value was recorded.
fn record<K: std::hash::Hash + Eq, V: Copy + PartialEq>(
    map: &mut FxHashMap<K, Option<V>>,
    key: K,
    value: V,
) {
    map.entry(key)
        .and_modify(|entry| {
            if *entry != Some(value) {
                *entry = None;
            }
        })
        .or_insert(Some(value));
}

impl Declarations {
    /// Scans the program tree, and numbers its nodes in the same walk.
    pub(super) fn scan(
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        options: &CompressOptions,
        track_globals: bool,
    ) -> (Self, TreeOrder) {
        let want_noinline = options.reduce_funcs || options.collapse_vars || options.inline;
        let want_pure = options.side_effects;
        let mut has_noinline = false;
        let mut has_pure = false;
        let comments = ast.comments();
        if (want_noinline || want_pure) && !comments.is_empty() {
            let source = ast.source().as_bytes();
            for comment in comments {
                if comment.kind == CommentKind::Block {
                    match ast.get_utf8(comment.value(source)).as_bytes().trim_ascii() {
                        b"@__NOINLINE__" | b"#__NOINLINE__" if want_noinline => has_noinline = true,
                        b"@__PURE__" | b"#__PURE__" if want_pure => has_pure = true,
                        _ => {}
                    }
                    if (!want_noinline || has_noinline) && (!want_pure || has_pure) {
                        break;
                    }
                }
            }
        }
        let node_count = ast.node_count();
        let mut declarations = Self::default();
        let symbol_count = semantic.iter_symbols().size_hint().1.unwrap_or(0);
        if symbol_count > 0 {
            declarations.symbol_decls = vec![DECL_EMPTY; symbol_count];
        }
        if track_globals {
            declarations.safe_global_reads = IdSet::with_capacity(node_count);
        }
        let track_callees = options.reduce_funcs || options.inline || options.side_effects;
        if node_count >= 512 {
            if track_callees {
                declarations.callees = IdSet::with_capacity(node_count);
            }
            declarations.top_level = IdSet::with_capacity(node_count);
            declarations.top_level_ifs = IdSet::with_capacity(node_count);
            declarations.joinable = IdSet::with_capacity(node_count);
        }
        let collect_write_only =
            options.unused && !options.keep_fn_names && !options.keep_class_names;
        let collect_writes = collect_write_only || (options.unused && options.collapse_vars);
        let collect_property_writes = options.unused && options.pristine_globals;
        let mut flags = 0u16;
        if options.dead_code {
            flags |= SCAN_STATEMENT_LISTS | SCAN_BRANCHES | SCAN_CONDITIONALS;
        }
        if options.conditionals && options.target >= 2020 {
            flags |= SCAN_CONDITIONALS | SCAN_RETURN_GUARDS;
            if options.target >= 2021 {
                flags |= SCAN_LOOPS;
            }
        }
        if options.reduce_funcs {
            flags |= SCAN_REDUCE_FUNCS | SCAN_LOOPS;
        }
        if track_callees {
            flags |= SCAN_CALLEES;
        }
        if options.inline {
            flags |= SCAN_INLINE;
        }
        if collect_writes {
            flags |= SCAN_WRITES;
        }
        if collect_write_only || collect_property_writes {
            flags |= SCAN_UNUSED_ASSIGNMENTS;
        }
        if collect_property_writes {
            flags |= SCAN_PROPERTY_WRITES;
        }
        if has_noinline {
            flags |= SCAN_NOINLINE;
        }
        if has_pure {
            flags |= SCAN_PURE;
        }
        if track_globals {
            flags |= SCAN_TRACK_GLOBALS;
        }
        if options.typeofs {
            flags |= SCAN_TYPEOFS;
        }
        let mut scan = Scan {
            ast,
            semantic,
            order: TreeOrder::with_capacity(node_count),
            flags,
            top_level_state: TopLevelState::None,
            async_generator: false,
            enclosing_fn: None,
            unused_assignments: Vec::new(),
            declarations,
        };
        scan.walk_program(ast.root_program());
        debug_assert!(scan.unused_assignments.is_empty());
        debug_assert!(!scan.async_generator);
        debug_assert!(scan.enclosing_fn.is_none());
        let declarations = scan.declarations;
        debug_assert!(declarations.private_names.is_sorted());
        debug_assert!(
            declarations
                .loops
                .windows(2)
                .all(|pair| pair[0].start < pair[1].start)
        );
        (declarations, scan.order)
    }

    /// Records the name of a function declaration that is in a block or is
    /// the body of an `if` outside strict code; see `block_functions`.
    #[inline]
    pub(super) fn record_block_function(
        &mut self,
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        symbol: SymbolId,
        info: Symbol,
    ) {
        let flags = info.flags;
        if !flags.contains(SymbolFlags::FUNCTION) {
            return;
        }
        // Strict code has no such binding in the enclosing function.
        let in_block = || {
            semantic.declarations(symbol).any(|declaration| {
                let scope = semantic.scope(declaration.scope);
                !scope.flags.strict
                    && !matches!(
                        scope.kind,
                        ScopeKind::Function
                            | ScopeKind::FunctionBody
                            | ScopeKind::Global
                            | ScopeKind::Module
                    )
            })
        };
        if flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION) || in_block() {
            let name = ast.get_wtf8(info.name).as_bytes().to_vec();
            self.block_functions.insert(name);
        }
    }

    #[inline]
    fn record_typeof_fn(&mut self, enclosing_fn: NodeId) {
        match self.typeof_fn {
            None => self.typeof_fn = Some(enclosing_fn),
            Some(first) if first == enclosing_fn => {}
            Some(_) => {
                if self.typeof_functions.last().copied() != Some(enclosing_fn) {
                    self.typeof_functions.push(enclosing_fn);
                }
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn grow_symbol_decls(&mut self, index: usize) {
        let new_len = (index + 1).next_power_of_two().max(8);
        self.symbol_decls.resize(new_len, DECL_EMPTY);
    }

    #[cold]
    #[inline(never)]
    fn spill_symbol(&mut self, symbol_idx: usize) {
        let existing = self.symbol_decls[symbol_idx];
        self.symbol_decls[symbol_idx] = DECL_OVERFLOW;
        let idx = (existing & DECL_INDEX_MASK) as usize;
        match existing & DECL_TAG_MASK {
            DECL_TAG_DECLARATOR | DECL_TAG_FUNC_DECLARATOR => {
                let (binding, decl) = self.declarator_list[idx];
                record(&mut self.overflow_declarators, binding, decl);
            }
            DECL_TAG_FUNCTION => {
                let (binding, function, _) = &mut self.function_list[idx];
                if let Some(function) = function.take() {
                    record(&mut self.overflow_functions, *binding, function);
                }
            }
            DECL_TAG_CLASS => {
                let (binding, class) = self.class_list[idx];
                record(&mut self.overflow_classes, binding, class);
            }
            _ => unreachable!(),
        }
    }

    #[inline]
    fn record_declarator(
        &mut self,
        symbol: Option<SymbolId>,
        binding: NodeId,
        decl: Declarator,
        is_function_init: bool,
    ) {
        let Some(symbol) = symbol else {
            record(&mut self.overflow_declarators, binding, decl);
            return;
        };
        let symbol_idx = symbol.index();
        if symbol_idx >= self.symbol_decls.len() {
            self.grow_symbol_decls(symbol_idx);
        }
        let slot = self.symbol_decls[symbol_idx];
        if slot == DECL_EMPTY {
            let idx = self.declarator_list.len() as u32;
            debug_assert!(idx <= DECL_INDEX_MASK);
            self.declarator_list.push((binding, decl));
            let tag = if is_function_init {
                DECL_TAG_FUNC_DECLARATOR
            } else {
                DECL_TAG_DECLARATOR
            };
            self.symbol_decls[symbol_idx] = tag | idx;
        } else {
            if slot != DECL_OVERFLOW {
                self.spill_symbol(symbol_idx);
            }
            record(&mut self.overflow_declarators, binding, decl);
        }
    }

    #[inline]
    fn record_function(
        &mut self,
        symbol: Option<SymbolId>,
        binding: NodeId,
        function: Function,
        params: parameters::ParamList,
    ) {
        let Some(symbol) = symbol else {
            record(&mut self.overflow_functions, binding, function);
            return;
        };
        let symbol_idx = symbol.index();
        if symbol_idx >= self.symbol_decls.len() {
            self.grow_symbol_decls(symbol_idx);
        }
        let slot = self.symbol_decls[symbol_idx];
        if slot == DECL_EMPTY {
            let idx = self.function_list.len() as u32;
            debug_assert!(idx <= DECL_INDEX_MASK);
            self.function_list.push((binding, Some(function), params));
            self.symbol_decls[symbol_idx] = DECL_TAG_FUNCTION | idx;
        } else {
            if slot != DECL_OVERFLOW {
                self.spill_symbol(symbol_idx);
            }
            record(&mut self.overflow_functions, binding, function);
        }
    }

    #[inline]
    fn record_class(&mut self, symbol: Option<SymbolId>, binding: NodeId, class: Class) {
        let Some(symbol) = symbol else {
            record(&mut self.overflow_classes, binding, class);
            return;
        };
        let symbol_idx = symbol.index();
        if symbol_idx >= self.symbol_decls.len() {
            self.grow_symbol_decls(symbol_idx);
        }
        let slot = self.symbol_decls[symbol_idx];
        if slot == DECL_EMPTY {
            let idx = self.class_list.len() as u32;
            debug_assert!(idx <= DECL_INDEX_MASK);
            self.class_list.push((binding, class));
            self.symbol_decls[symbol_idx] = DECL_TAG_CLASS | idx;
        } else {
            if slot != DECL_OVERFLOW {
                self.spill_symbol(symbol_idx);
            }
            record(&mut self.overflow_classes, binding, class);
        }
    }

    #[inline]
    fn is_function_var(&self, symbol: SymbolId) -> bool {
        self.symbol_decls
            .get(symbol.index())
            .is_some_and(|&slot| slot & DECL_TAG_MASK == DECL_TAG_FUNC_DECLARATOR)
    }

    #[inline]
    fn declarator(&self, symbol: SymbolId, binding: NodeId) -> Option<Declarator> {
        let raw = self
            .symbol_decls
            .get(symbol.index())
            .copied()
            .unwrap_or(DECL_EMPTY);
        let tag = raw & DECL_TAG_MASK;
        if tag == DECL_TAG_DECLARATOR || tag == DECL_TAG_FUNC_DECLARATOR {
            let (recorded, decl) = self.declarator_list[(raw & DECL_INDEX_MASK) as usize];
            return (recorded == binding).then_some(decl);
        }
        if raw == DECL_OVERFLOW {
            return self.overflow_declarators.get(&binding).copied().flatten();
        }
        None
    }

    #[inline]
    pub(super) fn function(&self, symbol: SymbolId, binding: NodeId) -> Option<Function> {
        let raw = self
            .symbol_decls
            .get(symbol.index())
            .copied()
            .unwrap_or(DECL_EMPTY);
        if raw & DECL_TAG_MASK == DECL_TAG_FUNCTION {
            let (recorded, function, _) = self.function_list[(raw & DECL_INDEX_MASK) as usize];
            return (recorded == binding).then_some(function).flatten();
        }
        if raw == DECL_OVERFLOW {
            return self.overflow_functions.get(&binding).copied().flatten();
        }
        None
    }

    /// The index in `function_list` of the only function declaration of
    /// `symbol` that is its only recorded declaration.
    #[inline]
    fn function_index(&self, symbol: SymbolId) -> Option<usize> {
        let raw = self
            .symbol_decls
            .get(symbol.index())
            .copied()
            .unwrap_or(DECL_EMPTY);
        (raw & DECL_TAG_MASK == DECL_TAG_FUNCTION).then_some((raw & DECL_INDEX_MASK) as usize)
    }

    fn iter_functions(&self) -> impl Iterator<Item = (NodeId, Function)> + '_ {
        self.function_list
            .iter()
            .filter_map(|&(binding, function, _)| function.map(|function| (binding, function)))
            .chain(
                self.overflow_functions
                    .iter()
                    .filter_map(|(&binding, &function)| {
                        function.map(|function| (binding, function))
                    }),
            )
    }

    #[inline]
    fn has_function(&self, symbol: SymbolId, binding: NodeId) -> bool {
        let raw = self
            .symbol_decls
            .get(symbol.index())
            .copied()
            .unwrap_or(DECL_EMPTY);
        if raw & DECL_TAG_MASK == DECL_TAG_FUNCTION {
            return self.function_list[(raw & DECL_INDEX_MASK) as usize].0 == binding;
        }
        raw == DECL_OVERFLOW && self.overflow_functions.contains_key(&binding)
    }

    #[inline]
    fn class(&self, symbol: SymbolId, binding: NodeId) -> Option<Class> {
        let raw = self
            .symbol_decls
            .get(symbol.index())
            .copied()
            .unwrap_or(DECL_EMPTY);
        if raw & DECL_TAG_MASK == DECL_TAG_CLASS {
            let (recorded, class) = self.class_list[(raw & DECL_INDEX_MASK) as usize];
            return (recorded == binding).then_some(class);
        }
        if raw == DECL_OVERFLOW {
            return self.overflow_classes.get(&binding).copied().flatten();
        }
        None
    }

    #[inline]
    fn has_class(&self, symbol: SymbolId, binding: NodeId) -> bool {
        let raw = self
            .symbol_decls
            .get(symbol.index())
            .copied()
            .unwrap_or(DECL_EMPTY);
        if raw & DECL_TAG_MASK == DECL_TAG_CLASS {
            return self.class_list[(raw & DECL_INDEX_MASK) as usize].0 == binding;
        }
        raw == DECL_OVERFLOW && self.overflow_classes.contains_key(&binding)
    }

    #[inline]
    fn unmark_member_global(&mut self, ast: &Ast<'_>, member: MemberExpression) {
        if let Some(name) = super::calls::property_name(ast, member) {
            let bytes = name.as_bytes();
            if let Some(index) = super::collapse::stable_global_index(bytes) {
                self.patched_globals |= 1 << index;
            } else {
                self.patched_numeric_globals |= super::builtins::numeric_global_bit(bytes);
            }
        }
        let object = unwrap_parens(ast, member.object(ast));
        match ast.expr_data(object) {
            ExprData::IdentifierReference(_) => {
                self.safe_global_reads.remove(object.node_id());
            }
            ExprData::MemberExpression(object) => {
                if let Some(name) = super::calls::property_name(ast, object)
                    && let Some(index) = super::collapse::stable_global_index(name.as_bytes())
                {
                    self.patched_globals |= 1 << index;
                }
            }
            _ => {}
        }
    }

    #[inline]
    fn unmark_expr_member_global(&mut self, ast: &Ast<'_>, expr: Expr) {
        let expr = unwrap_parens(ast, expr);
        if let ExprData::MemberExpression(member) = ast.expr_data(expr) {
            self.unmark_member_global(ast, member);
        }
    }

    #[inline]
    fn unmark_binding_pattern_member_global(&mut self, ast: &Ast<'_>, pattern: BindingPattern) {
        if let BindingPatternData::SimpleAssignmentTarget(target) =
            ast.binding_pattern_data(pattern)
            && let SimpleAssignmentTargetData::MemberExpression(member) =
                ast.simple_assignment_target_data(target)
        {
            self.unmark_member_global(ast, member);
        }
    }
    /// Records the annotated calls in the expression of an expression
    /// statement; see `unused_calls`.
    fn unused_calls(&mut self, ast: &Ast<'_>, expr: Expr) {
        let expr = skip_parentheses(ast, expr);
        match ast.expr_data(expr) {
            ExprData::SequenceExpression(sequence) => {
                for id in sequence.expressions(ast).iter() {
                    self.unused_calls(ast, ast.get_node_in_sub_range(id));
                }
            }
            ExprData::CallExpression(_) | ExprData::NewExpression(_)
                if pure_arguments(ast, expr).is_some() =>
            {
                self.unused_calls.push(expr);
            }
            _ => {}
        }
    }

    /// Whether the code at `extent` contains a private name.
    pub(super) fn has_private_name(&self, extent: Extent) -> bool {
        let first = self
            .private_names
            .partition_point(|&start| start < extent.start);
        self.private_names
            .get(first)
            .is_some_and(|&start| start < extent.end)
    }

    /// Records the `var` declarations of a statement in an `if` branch that
    /// may join the top level, and of the blocks and `if` branches in it.
    fn joinable_statement(&mut self, ast: &Ast<'_>, statement: Stmt) {
        match ast.kind_data(statement.node_id()) {
            NodeKindData::VariableDeclaration(declaration) => {
                if declaration.kind(ast) == VariableKind::Var {
                    self.joinable.insert(declaration.node_id());
                }
            }
            NodeKindData::BlockStatement(block) => {
                for id in block.body(ast).iter() {
                    self.joinable_statement(ast, ast.get_node_in_sub_range(id));
                }
            }
            NodeKindData::IfStatement(statement) => {
                self.joinable_statement(ast, statement.consequent(ast));
                if let Some(alternate) = statement.alternate(ast) {
                    self.joinable_statement(ast, alternate);
                }
            }
            _ => {}
        }
    }

    /// Records the `var` declarations and `if` statements of a statement
    /// that runs whenever a statement of a function body or a program would.
    /// `branches` holds the decided `if` statements, whose kept branches run
    /// too. Returns whether it records a declaration.
    fn top_level_statement(
        &mut self,
        ast: &Ast<'_>,
        statement: Stmt,
        branches: &FxHashMap<NodeId, bool>,
    ) -> bool {
        match ast.kind_data(statement.node_id()) {
            NodeKindData::VariableDeclaration(declaration)
                if declaration.kind(ast) == VariableKind::Var =>
            {
                self.top_level.insert(declaration.node_id())
            }
            // A labeled block can end early.
            NodeKindData::BlockStatement(block) => {
                let mut changed = false;
                for id in block.body(ast).iter() {
                    changed |=
                        self.top_level_statement(ast, ast.get_node_in_sub_range(id), branches);
                }
                changed
            }
            NodeKindData::IfStatement(if_statement) => {
                self.top_level_ifs.insert(statement.node_id());
                let kept = match branches.get(&statement.node_id()) {
                    Some(true) => Some(if_statement.consequent(ast)),
                    Some(false) => if_statement.alternate(ast),
                    None => {
                        // Either branch may be kept.
                        self.joinable_statement(ast, if_statement.consequent(ast));
                        if let Some(alternate) = if_statement.alternate(ast) {
                            self.joinable_statement(ast, alternate);
                        }
                        None
                    }
                };
                kept.is_some_and(|kept| self.top_level_statement(ast, kept, branches))
            }
            _ => false,
        }
    }

    /// The first tree position after initialization of a fresh function, or zero
    /// for a hoisted function declaration. The caller excludes nested code.
    fn function_init_end(
        &self,
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        declaration: Declaration,
    ) -> Option<u32> {
        if self.has_function(declaration.symbol, declaration.node) {
            return Some(0);
        }
        let declarator = self.statement(declaration.symbol, declaration.node)?;
        let init = skip_parentheses(ast, declarator.init?);
        if !matches!(
            ast.expr_data(init),
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
        ) {
            return None;
        }
        let dominates = match declarator.kind {
            VariableKind::Var => self.top_level.contains(declarator.holder.node_id()),
            // A switch can jump past a lexical initialization.
            VariableKind::Let | VariableKind::Const => {
                ast.node_kind(semantic.scope(declaration.scope).node) != NodeKind::SwitchStatement
            }
            _ => false,
        };
        dominates.then_some(declarator.extent.end)
    }

    /// Whether a `var` declaration is in `top_level` or may join it.
    pub(super) fn joinable(&self, declaration: NodeId) -> bool {
        self.top_level.contains(declaration) || self.joinable.contains(declaration)
    }

    /// Whether a `let` or `const` named `name` can keep a function in a
    /// nested block from binding its name in the enclosing function.
    pub(super) fn blocks_function(&self, ast: &Ast<'_>, name: AstWtf8) -> bool {
        !self.block_functions.is_empty()
            && self.block_functions.contains(ast.get_wtf8(name).as_bytes())
    }

    /// The declarator of a binding and the declaration statement that holds
    /// it. Declarators in loop heads are excluded.
    #[inline]
    pub(super) fn statement(&self, symbol: SymbolId, binding: NodeId) -> Option<Declarator> {
        let declarator = self.declarator(symbol, binding)?;
        (!self.loop_heads.contains(declarator.holder.node_id())).then_some(declarator)
    }
}

pub(super) struct Context<'s, 'a> {
    pub(super) semantic: &'s Semantic<'a>,
    pub(super) options: &'s CompressOptions,
    /// Symbols that only local code can see: those declared inside a
    /// function, and with `top_level`, top-level symbols that are not
    /// exported.
    pub(super) in_function: &'s IdSet<SymbolId>,
    /// Constants of global reads and property chains.
    pub(super) globals: &'s FxHashMap<NodeId, Constant>,
    /// Keys of `globals`, tested before hashing during constant evaluation.
    pub(super) globals_set: &'s IdSet<NodeId>,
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
}

impl Reduction {
    /// Whether a `let` or `const` named `name` can keep a function in a
    /// nested block from binding its name in the enclosing function; see
    /// `Declarations::blocks_function`.
    pub(super) fn blocks_function(&self, ast: &Ast<'_>, name: AstWtf8) -> bool {
        !self.block_functions.is_empty()
            && self.block_functions.contains(ast.get_wtf8(name).as_bytes())
    }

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
                    recheck_extents: None,
                },
            );
            return reduction;
        }
        reduction.block_functions = declarations.block_functions.clone();
        if options.reduce_funcs {
            reduction.moved = MovedFunctions::collect(ast, context, declarations);
            reduction.update_moved(ast, context, declarations);
        }
        if options.unused {
            let check_write_only = !options.keep_fn_names
                && !options.keep_class_names
                && !declarations.writes.is_empty();
            let mut var_statements = IdSet::default();
            for entry in context.semantic.iter_symbols() {
                let Some(kind) = removable_kind(ast, context, declarations, entry.id, entry.symbol)
                else {
                    continue;
                };
                reduction.removable.insert(entry.id);
                match kind {
                    RemovableKind::Trackable { extent } => {
                        reduction.trackable.push((entry.id, extent));
                    }
                    RemovableKind::TrackableVar {
                        declaration,
                        declarator,
                    } => {
                        reduction.trackable.push((entry.id, declarator.extent));
                        if check_write_only && declarator.kind == VariableKind::Var {
                            var_statements.insert(entry.id);
                        }
                        if options.reduce_vars {
                            reduction.try_push_inline_candidate(
                                ast,
                                context,
                                declarations,
                                entry.id,
                                declaration,
                                declarator,
                            );
                        }
                    }
                    RemovableKind::LoopHead => {}
                }
            }
            if check_write_only {
                reduction.collect_write_only(context, &var_statements, &declarations.writes);
            }
            if options.pristine_globals && !declarations.property_writes.is_empty() {
                reduction.collect_property_writes(ast, context, declarations);
            }
            if options.reduce_vars {
                reduction.finish_inline_candidates(context);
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
        let mut trim_state = options.side_effects.then(|| TrimState::new(declarations));
        // Inline trivial multi-call local wrappers and drop unused pure
        // arguments before deciding single-use moves so newly unused or
        // single-use declarations are handled in the same pass.
        let mut shorthand_values: Option<IdSet<NodeId>> = None;
        let mut move_state: Option<Box<MoveDecisionState<'s>>> = None;
        let (mut prelim_trimmed, mut prelim_iife) = loop {
            let before = reduction.removed_count;
            let inlined_wrappers = options.inline
                && !reduction.wrapper_candidates.is_empty()
                && reduction.inline_wrappers(ast, context, declarations);
            let mut dropped_args = Vec::new();
            let mut iife_result = PrelimIife::None;
            if options.iife_params && !declarations.iife_calls.is_empty() {
                let mut iife_trimmed = FxHashMap::default();
                let (kept, undefined) = parameters::trailing_parameters(
                    ast,
                    Some(parameters::Calls {
                        iife: &declarations.iife_calls,
                        symbols: &declarations.param_symbols,
                        moved: &[],
                        moved_symbols: &[],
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
            if !dropped_args.is_empty() {
                reduction.remove_dropped_arg_references(ast, context, &dropped_args);
            }
            if !inlined_wrappers && reduction.removed_count == before {
                break (options.side_effects.then_some(call_trimmed), iife_result);
            }
            reduction.reduce(ast, context, declarations);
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
                PrelimIife::Empty if moved_calls.calls.is_empty() => FxHashMap::default(),
                PrelimIife::Empty => reduction.apply_prelim_iife(
                    ast,
                    context,
                    None,
                    &moved_calls,
                    &mut trimmed_args,
                    &mut dropped_args,
                    &mut shorthand_values,
                ),
                PrelimIife::NonEmpty(boxed) => reduction.apply_prelim_iife(
                    ast,
                    context,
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
            if !dropped_args.is_empty() {
                reduction.remove_dropped_arg_references(ast, context, &dropped_args);
            }
            let new_inlined = reduction.inlined.len() > inlined;
            let new_removed = reduction.removed_count > removed_before;
            if !new_removed && (!options.dead_code || !new_inlined) {
                break;
            }
            let removed = reduction.removed_count;
            reduction.reduce(ast, context, declarations);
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
                        reduction.remove_dropped_arg_references(ast, context, &dropped_args);
                    }
                }
                break;
            }
            moved_calls = reduction.collect_moved_calls(ast, context, declarations);
        }
        let semantic = context.semantic;
        for symbol in reduction.removed_symbols.iter() {
            let info = semantic.symbol(symbol);
            let declaration = semantic.declaration(info.declaration);
            reduction.removed.insert(declaration.node);
            if info.flags.contains(SymbolFlags::FUNCTION) {
                reduction.functions.insert(declaration.node);
            } else if info.flags.contains(SymbolFlags::CLASS)
                && declarations.has_class(symbol, declaration.node)
            {
                reduction.classes.insert(declaration.node);
            } else if let Some((_, true)) = reduction.container(ast, context, declarations, symbol)
            {
                reduction.constant_bindings.insert(declaration.node);
            }
        }
        // The remaining candidates have initializers with side effects.
        for &symbol in &reduction.pending {
            let declaration = semantic.declaration(semantic.symbol(symbol).declaration);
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

    /// Removes unused declarations, decides branches and moves, and
    /// inlines constants, until none of them finds more.
    fn reduce(
        &mut self,
        ast: &mut Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &mut Declarations,
    ) {
        let options = context.options;
        // Removing code can remove the writes that keep a binding from being
        // inlined, and inlining can make an initializer or a test constant.
        // Within one round, an initializer reads only bindings inlined before
        // it.
        let mut removed_references = usize::MAX;
        loop {
            // A kept branch can move `var` declarations to the top level,
            // where they can be inlined.
            let joined = options.dead_code && self.decide_branches(ast, context, declarations);
            // A decided branch can always jump.
            if options.dead_code {
                let mut ready = std::mem::take(&mut self.ready);
                self.remove_unreachable(ast, context, declarations, &mut ready);
                self.ready = ready;
            }
            if options.unused {
                self.remove_unused(ast, context, declarations);
            }
            // Removed code can leave a function with one use.
            if options.reduce_funcs {
                self.update_moved(ast, context, declarations);
            }
            if !options.reduce_vars || self.removed_count == removed_references && !joined {
                break;
            }
            removed_references = self.removed_count;
            if !self.inline(ast, context, declarations) {
                break;
            }
        }
    }

    /// Decides which candidate functions move. A repeated decision applies
    /// only when every function that moved still moves, because
    /// reductions depend on those moves. Returns whether it applies.
    fn decide_moves<'s, 'a>(
        &mut self,
        ast: &Ast<'a>,
        context: &Context<'s, 'a>,
        state: &mut Option<Box<MoveDecisionState<'s>>>,
    ) -> bool {
        if state.is_none() && !self.moved.has_candidates() {
            return true;
        }
        let mut moved = std::mem::take(&mut self.moved);
        let applied = moved.decide(
            ast,
            context,
            &|symbol| {
                self.removed_symbols.contains(symbol)
                    || self.inlined_symbols.contains(symbol)
                    // A function expression loses an unused name.
                    || context.options.unused
                        && !context.options.keep_fn_names
                        && context
                            .semantic
                            .symbol(symbol)
                            .flags
                            .contains(SymbolFlags::FUNCTION_EXPRESSION)
                        && context.semantic.uses(symbol).is_empty()
            },
            &|id| {
                self.is_removed(id)
                    || self
                        .inlined_set
                        .contains(context.semantic.reference(id).node)
            },
            state,
        );
        self.moved = moved;
        applied
    }

    /// Collects the calls whose callee is a function that `decide_moves`
    /// moved to that use.
    fn collect_moved_calls(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) -> MovedCalls {
        let mut moved = MovedCalls::default();
        if self.moved.uses.is_empty() {
            return moved;
        }
        let semantic = context.semantic;
        for callee_call in declarations
            .callee_calls
            .iter()
            .filter(|call| self.moved.use_nodes.contains(call.callee))
        {
            let Some(&function) = self.moved.uses.get(&callee_call.callee) else {
                continue;
            };
            let NodeKindData::CallExpression(call) = ast.kind_data(callee_call.call) else {
                continue;
            };
            // The parameters of a function declaration are known.
            let declared = semantic
                .reference_of(callee_call.callee)
                .and_then(|id| semantic.reference(id).symbol)
                .and_then(|symbol| declarations.function_index(symbol))
                .map(|index| declarations.function_list[index])
                .filter(|(_, declared, _)| {
                    declared.is_some_and(|declared| declared.node_id() == function.node_id())
                });
            let iife = match declared {
                Some((_, _, params)) => Some(parameters::Iife::moved(
                    call,
                    function.node_id(),
                    params.copy(&declarations.param_symbols, &mut moved.symbols),
                    callee_call.arguments,
                )),
                None => parameters::Iife::read(ast, semantic, call, function, &mut moved.symbols),
            };
            moved.calls.extend(iife);
        }
        moved
    }

    /// Collects candidate trivial multi-call local wrapper functions after the
    /// initial reduction pass. Cheap body shape checks run first to skip
    /// non-trivial functions before inspecting semantic uses or walking bodies.
    fn collect_wrapper_candidates(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        if declarations.callee_calls.is_empty() {
            return;
        }
        let semantic = context.semantic;
        let has_comments = !ast.comments().is_empty();
        for (name, function) in declarations.iter_functions() {
            if function.generator(ast) || function.r#async(ast) {
                continue;
            }
            let body = function.body(ast);
            if !body.directives(ast).is_empty() {
                continue;
            }
            let statements = body.body(ast);
            let returned_expr = match statements.len() {
                0 => None,
                1 => {
                    let StmtData::ReturnStatement(ret) =
                        ast.stmt_data(statements.get_node(ast, 0).unwrap())
                    else {
                        continue;
                    };
                    ret.argument(ast)
                }
                _ => continue,
            };
            let params = function.params(ast);
            if params.rest(ast).is_some() {
                continue;
            }
            let Some(symbol) = semantic.symbol_of(name) else {
                continue;
            };
            if self.removed_symbols.contains(symbol) {
                continue;
            }
            let uses = semantic.uses(symbol);
            if uses.len() < 2 {
                continue;
            }
            let flags = semantic.symbol(symbol).flags;
            if !flags.contains(SymbolFlags::FUNCTION)
                || flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
                || !context.in_function.contains(symbol)
                || context.dynamic.contains(semantic, symbol)
            {
                continue;
            }
            let mut decls = semantic.declarations(symbol);
            let (Some(declaration), None) = (decls.next(), decls.next()) else {
                continue;
            };
            if declaration.node != name
                || !matches!(
                    semantic.scope(declaration.scope).kind,
                    ScopeKind::Function | ScopeKind::FunctionBody
                )
            {
                continue;
            }
            // Without dynamic lookup, no scope is visible to it.
            let check_dynamic = if context.dynamic.is_empty() {
                None
            } else {
                match semantic.scope_of(function.node_id()) {
                    Some(scope) => {
                        if context.dynamic.is_visible(scope) {
                            continue;
                        }
                        None
                    }
                    None => Some(context.dynamic),
                }
            };
            if has_comments && noinline(ast, ast.span(function.node_id())) {
                continue;
            }
            if context.not_read_only.contains(symbol)
                || uses
                    .iter()
                    .filter(|&&id| !self.is_removed(id))
                    .nth(1)
                    .is_none()
            {
                continue;
            }
            if !simple_params(ast, semantic, check_dynamic, params) {
                continue;
            }
            let kind = match returned_expr {
                None => WrapperKind::Empty,
                Some(expr) => {
                    let value = skip_parentheses(ast, expr);
                    let kind = classify_wrapper_value(ast, semantic, params, value);
                    if matches!(
                        kind,
                        WrapperKind::Expr(expr)
                            if matches!(
                                self.eval::<true, false>(ast, context, declarations, expr),
                                Eval::Never | Eval::Constant(Value::BigInt)
                            )
                    ) {
                        continue;
                    }
                    if iife::uses_function_context(ast, function) {
                        continue;
                    }
                    kind
                }
            };
            self.wrapper_candidates.push(WrapperCandidate {
                symbol,
                binding: name,
                function,
                kind,
            });
        }
    }

    /// Applies cached preliminary IIFE parameter-trimming results and merges
    /// any newly moved calls without re-inspecting `declarations.iife_calls`.
    #[expect(clippy::too_many_arguments)]
    fn apply_prelim_iife(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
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
        let moved_undefined = if moved_calls.calls.is_empty() {
            Vec::new()
        } else {
            let (moved_kept, moved_undefined) = parameters::trailing_parameters(
                ast,
                Some(parameters::Calls {
                    iife: &[],
                    symbols: &[],
                    moved: &moved_calls.calls,
                    moved_symbols: &moved_calls.symbols,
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
    fn trailing_parameters(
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
            symbols: &declarations.param_symbols,
            moved: &moved_calls.calls,
            moved_symbols: &moved_calls.symbols,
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
                recheck_extents: context
                    .options
                    .dead_code
                    .then_some(&mut self.recheck_extents),
            },
        );
        kept
    }

    /// Removes references inside arguments dropped by `#1329` / `#1346`.
    fn remove_dropped_arg_references(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        dropped_args: &[Expr],
    ) {
        let mut ready = std::mem::take(&mut self.ready);
        let mut finder = References {
            ast,
            semantic: context.semantic,
            found: Vec::new(),
        };
        for &arg in dropped_args {
            arg.visit_with(&mut finder);
        }
        for id in finder.found {
            self.remove_reference(context, id, &mut ready);
        }
        self.ready = ready;
    }

    /// Inlines trivial multi-call local wrapper functions (`function id(a, b) { return b }`
    /// or constant-returning wrappers) when all live uses are direct qualifying calls,
    /// and marks the wrapper function for removal in the same pass.
    fn inline_wrappers(
        &mut self,
        ast: &mut Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) -> bool {
        let semantic = context.semantic;
        let has_comments = !ast.comments().is_empty();
        let candidates = std::mem::take(&mut self.wrapper_candidates);
        let mut remaining = Vec::new();
        let mut any_changed = false;
        let mut current = candidates;
        loop {
            let mut round_changed = false;
            remaining.clear();
            for idx in 0..current.len() {
                let candidate = current[idx];
                if self.removed_symbols.contains(candidate.symbol) {
                    continue;
                }
                let body = match candidate.kind {
                    WrapperKind::Param(index) => WrapperBody::Param {
                        index,
                        keep_trailing: false,
                    },
                    WrapperKind::Empty => WrapperBody::Constant(Constant::Undefined),
                    WrapperKind::Expr(expr) => {
                        match self.eval::<true, false>(ast, context, declarations, expr) {
                            Eval::Constant(value) => {
                                let constant = match value {
                                    Value::Undefined => Constant::Undefined,
                                    Value::Null => Constant::Null,
                                    Value::Boolean(v) => Constant::Boolean(v),
                                    Value::Number(v) => Constant::Number(v),
                                    Value::String(v) => Constant::String(ast.add_wtf8(v)),
                                    Value::BigInt => continue,
                                };
                                WrapperBody::Constant(constant)
                            }
                            Eval::Pending => {
                                remaining.push(candidate);
                                continue;
                            }
                            Eval::Never => continue,
                        }
                    }
                };
                let uses: Vec<ReferenceId> = self.live_uses(semantic, candidate.symbol).collect();
                if uses.len() < 2 {
                    continue;
                }
                if !uses.iter().all(|&use_id| {
                    let reference = semantic.reference(use_id);
                    let use_node = reference.node;
                    reference.resolution() == NameResolution::Resolved(candidate.symbol)
                        && declarations.callees.contains(use_node)
                        && !declarations.noinline.contains(use_node)
                }) {
                    remaining.push(candidate);
                    continue;
                }
                if !self.wrapper_callee_calls_built {
                    let mut wanted = IdSet::default();
                    for &c in remaining.iter().chain(&current[idx..]) {
                        for &id in semantic.uses(c.symbol) {
                            let node = semantic.reference(id).node;
                            if declarations.callees.contains(node) {
                                wanted.insert(node);
                            }
                        }
                    }
                    for call in &declarations.callee_calls {
                        if wanted.contains(call.callee) {
                            self.wrapper_callee_calls.insert(call.callee, call.call);
                        }
                    }
                    self.wrapper_callee_calls_built = true;
                }
                let mut calls = Vec::with_capacity(uses.len());
                let mut missing_param_calls = 0usize;
                let mut all_ok = true;
                for &use_id in &uses {
                    let use_node = semantic.reference(use_id).node;
                    let Some(&call_node) = self.wrapper_callee_calls.get(&use_node) else {
                        all_ok = false;
                        break;
                    };
                    if context.dropped_calls.contains(call_node) {
                        all_ok = false;
                        break;
                    }
                    let NodeKindData::CallExpression(call) = ast.kind_data(call_node) else {
                        all_ok = false;
                        break;
                    };
                    if call.optional(ast)
                        || has_comments && pure_annotation(ast, ast.span(call_node))
                    {
                        all_ok = false;
                        break;
                    }
                    let arguments = call.arguments(ast);
                    if arguments.iter().any(|id| {
                        matches!(
                            ast.argument_data(ast.get_node_in_sub_range(id)),
                            ArgumentData::SpreadElement(_)
                        )
                    }) {
                        all_ok = false;
                        break;
                    }
                    let mut call_body = body;
                    if let WrapperBody::Param { index, .. } = body {
                        if index >= arguments.len() {
                            missing_param_calls += 1;
                        } else if index + 1 < arguments.len() {
                            let ArgumentData::Expr(returned) =
                                ast.argument_data(arguments.get_node(ast, index).unwrap())
                            else {
                                all_ok = false;
                                break;
                            };
                            let returned_const = self
                                .constant(ast, context, declarations, returned)
                                .is_some();
                            if !returned_const {
                                let trailing_pure = ((index + 1)..arguments.len()).all(|i| {
                                    let ArgumentData::Expr(arg) =
                                        ast.argument_data(arguments.get_node(ast, i).unwrap())
                                    else {
                                        return false;
                                    };
                                    if context.options.side_effects {
                                        self.expr_is_pure(ast, context, arg)
                                    } else {
                                        !may_have_side_effects(ast, arg)
                                    }
                                });
                                if !trailing_pure {
                                    all_ok = false;
                                    break;
                                }
                            } else {
                                call_body = WrapperBody::Param {
                                    index,
                                    keep_trailing: true,
                                };
                            }
                        }
                    }
                    calls.push((use_id, call, call_body));
                }
                if !all_ok {
                    remaining.push(candidate);
                    continue;
                }
                // Size guard for constant wrappers and missing-arg `void 0` substitutions.
                let name_len = (context.name_length)(ast, candidate.binding);
                match body {
                    WrapperBody::Constant(constant) => {
                        let Some(const_cost) = cost(constant.value(ast), context.options.booleans)
                        else {
                            continue;
                        };
                        let decl_overhead = if matches!(candidate.kind, WrapperKind::Empty) {
                            13 + name_len
                        } else {
                            20 + name_len + const_cost
                        };
                        if calls.len().saturating_mul(const_cost)
                            > calls.len().saturating_mul(name_len + 2) + decl_overhead
                        {
                            remaining.push(candidate);
                            continue;
                        }
                    }
                    WrapperBody::Param { .. } if missing_param_calls > 0 => {
                        let decl_overhead = 20 + name_len;
                        if missing_param_calls.saturating_mul("void 0".len())
                            > missing_param_calls.saturating_mul(name_len + 2) + decl_overhead
                        {
                            remaining.push(candidate);
                            continue;
                        }
                    }
                    WrapperBody::Param { .. } => {}
                }
                // Accept this wrapper: inline all its direct calls and remove its declaration.
                self.removed_symbols.insert(candidate.symbol);
                if let Some(slot) = self.unused_states.get_mut(candidate.symbol.index()) {
                    *slot = UnusedState::None;
                }
                let mut ready = std::mem::take(&mut self.ready);
                self.remove_references(
                    ast,
                    context,
                    Container::Function(candidate.function),
                    &mut ready,
                );
                for (use_id, call, call_body) in calls {
                    self.wrapper_calls.insert(call.node_id(), call_body);
                    self.remove_reference(context, use_id, &mut ready);
                    let arguments = call.arguments(ast);
                    let mut finder = References {
                        ast,
                        semantic,
                        found: Vec::new(),
                    };
                    let mut reads = Vec::new();
                    match call_body {
                        WrapperBody::Param {
                            index,
                            keep_trailing,
                        } => {
                            if context.options.side_effects {
                                let pure = |node| self.pure_local_read(ast, context, node);
                                for i in 0..index.min(arguments.len()) {
                                    if let ArgumentData::Expr(arg) =
                                        ast.argument_data(arguments.get_node(ast, i).unwrap())
                                    {
                                        dropped_parts(
                                            ast,
                                            arg,
                                            context.options,
                                            &mut finder,
                                            &pure,
                                            &mut reads,
                                        );
                                    }
                                }
                            }
                            if index + 1 < arguments.len() {
                                for i in (index + 1)..arguments.len() {
                                    if let ArgumentData::Expr(arg) =
                                        ast.argument_data(arguments.get_node(ast, i).unwrap())
                                    {
                                        if keep_trailing {
                                            if context.options.side_effects {
                                                let pure =
                                                    |node| self.pure_local_read(ast, context, node);
                                                dropped_parts(
                                                    ast,
                                                    arg,
                                                    context.options,
                                                    &mut finder,
                                                    &pure,
                                                    &mut reads,
                                                );
                                            }
                                        } else {
                                            arg.visit_with(&mut finder);
                                        }
                                    }
                                }
                            }
                        }
                        WrapperBody::Constant(_) => {
                            if context.options.side_effects {
                                let pure = |node| self.pure_local_read(ast, context, node);
                                for id in arguments.iter() {
                                    if let ArgumentData::Expr(arg) =
                                        ast.argument_data(ast.get_node_in_sub_range(id))
                                    {
                                        dropped_parts(
                                            ast,
                                            arg,
                                            context.options,
                                            &mut finder,
                                            &pure,
                                            &mut reads,
                                        );
                                    }
                                }
                            }
                        }
                    }
                    for read in reads {
                        self.dropped_reads.insert(read);
                    }
                    for id in finder.found {
                        self.remove_reference(context, id, &mut ready);
                    }
                }
                self.ready = ready;
                round_changed = true;
                any_changed = true;
            }
            if !round_changed {
                break;
            }
            current = std::mem::take(&mut remaining);
        }
        self.wrapper_candidates = remaining;
        any_changed
    }

    /// Drops unused trailing side-effect-free arguments at proven local
    /// function call sites and IIFE call sites (`#1329`).
    #[expect(clippy::too_many_arguments)]
    fn trim_call_arguments(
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
        if !state.functions.is_empty() {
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
            let calls = state
                .calls
                .get_or_insert_with(|| TrimState::collect_calls(context, declarations, self));
            for &tc in calls.iter() {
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
                if let NodeKindData::CallExpression(call) = ast.kind_data(tc.call) {
                    self.trim_single_call(ast, context, call, needed, trimmed_args, dropped_args);
                }
            }
        }
        // Also trim trailing pure arguments on IIFE calls (including moved ones).
        self.trim_iife_calls(ast, context, declarations, trimmed_args, dropped_args);
        self.trim_moved_calls(ast, context, moved_calls, trimmed_args, dropped_args);
    }

    /// The fewest leading arguments that a call of a function expression
    /// with `params` needs, or `None` when the call keeps all of them.
    fn iife_needed_args(
        &self,
        context: &Context<'_, '_>,
        function: NodeId,
        arrow: bool,
        params: parameters::ParamList,
        symbols: &[u32],
    ) -> Option<usize> {
        let semantic = context.semantic;
        if !arrow && context.own_arguments.contains(function) {
            return None;
        }
        let dynamic = context.dynamic;
        let check_dynamic = !dynamic.is_empty()
            && match semantic.scope_of(function) {
                Some(scope) => {
                    if dynamic.is_visible(scope) {
                        return None;
                    }
                    false
                }
                None => true,
            };
        params.max_needed_args(symbols, |symbol| {
            !(check_dynamic && dynamic.contains(semantic, symbol))
                && !self.is_used(semantic, symbol)
        })
    }

    /// Drops unused trailing side-effect-free arguments of the calls of
    /// function expressions.
    fn trim_iife_calls(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        trimmed_args: &mut FxHashMap<NodeId, parameters::TrimmedArgs>,
        dropped_args: &mut Vec<Expr>,
    ) {
        self.trim_iifes(
            ast,
            context,
            &declarations.iife_calls,
            &declarations.param_symbols,
            trimmed_args,
            dropped_args,
        );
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
        for iife in calls {
            if let Some(needed) =
                self.iife_needed_args(context, iife.function, iife.arrow, iife.list, symbols)
                && (iife.arguments as usize) > needed
            {
                self.trim_single_call(ast, context, iife.call, needed, trimmed_args, dropped_args);
            }
        }
    }

    /// Drops unused trailing side-effect-free arguments of the calls that
    /// functions move to.
    fn trim_moved_calls(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        calls: &MovedCalls,
        trimmed_args: &mut FxHashMap<NodeId, parameters::TrimmedArgs>,
        dropped_args: &mut Vec<Expr>,
    ) {
        self.trim_iifes(
            ast,
            context,
            &calls.calls,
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
        let call_node = call.node_id();
        if call.optional(ast)
            || context.dropped_calls.contains(call_node)
            || !self.wrapper_calls.is_empty() && self.wrapper_calls.contains_key(&call_node)
        {
            return;
        }
        let arguments = call.arguments(ast);
        let arg_len = arguments.len();
        if arg_len <= needed {
            return;
        }
        // A spread before `needed` can expand to zero elements and shift
        // later arguments left into needed parameter slots.
        for index in 0..needed {
            if matches!(
                ast.argument_data(arguments.get_node(ast, index).unwrap()),
                ArgumentData::SpreadElement(_)
            ) {
                return;
            }
        }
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
            record_trimmed_len(trimmed_args, call_node, kept_len);
        }
    }

    /// Whether `expr` is side-effect-free under current analysis state.
    fn expr_is_pure(&self, ast: &Ast<'_>, context: &Context<'_, '_>, expr: Expr) -> bool {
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

    fn is_pure_read(&self, ast: &Ast<'_>, context: &Context<'_, '_>, node: NodeId) -> bool {
        if context.globals_set.contains(node) || self.inlined_set.contains(node) {
            return true;
        }
        if self.pure_local_read(ast, context, node) {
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
        if !reference.flags.is_read_only() || context.dynamic.contains(semantic, symbol) {
            return false;
        }
        let flags = semantic.symbol(symbol).flags;
        super::is_initialized(flags)
            && !flags.contains(SymbolFlags::FUNCTION_EXPRESSION)
            && !semantic.declarations(symbol).any(|declaration| {
                super::is_global_var(semantic.scope(declaration.scope).kind, declaration.flags)
                    || declaration
                        .flags
                        .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
                        && super::parameters_end(ast, semantic, context.order, declaration.scope)
                            .is_none_or(|end| end != 0 && context.order.start(node) < end)
            })
    }

    /// Records `symbol` if it is a binding that `collapse_vars` can remove: a
    /// local variable declared once by a declaration statement, with an
    /// initializer that is not a primitive constant, and with one use
    /// outside removed code that is a read after the declarator, outside
    /// functions and classes. The traversal moves the initializer only into
    /// a read in the following code of the same statement list.
    pub(super) fn collect_collapse_read(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
        info: Symbol,
    ) {
        let semantic = context.semantic;
        // Only the conditionals rewrite removes a repeated read.
        let max_uses = if context.options.conditionals { 2 } else { 1 };
        // Most symbols have no use or more than one.
        let uses = semantic.uses(symbol).len();
        if uses == 0
            || uses > max_uses && self.removed_count == 0
            || !info.flags.intersects(
                SymbolFlags::FUNCTION_SCOPED_VAR
                    | SymbolFlags::BLOCK_SCOPED_VAR
                    | SymbolFlags::CONST_VAR,
            )
            || !context.in_function.contains(symbol)
            || self.removed_symbols.contains(symbol)
            || self.inlined_symbols.contains(symbol)
        {
            return;
        }
        let mut uses = self.live_uses(semantic, symbol);
        let (Some(read), second, None) = (uses.next(), uses.next(), uses.next()) else {
            return;
        };
        drop(uses);
        if second.is_some() && max_uses < 2 {
            return;
        }
        // `arguments` can also name the arguments object, and a value
        // in place of `__proto__` in `{ __proto__ }` sets the prototype.
        if matches!(
            ast.get_wtf8(info.name).as_bytes(),
            b"arguments" | b"__proto__"
        ) {
            return;
        }
        let mut iter = semantic.declarations(symbol);
        let (Some(declaration), None) = (iter.next(), iter.next()) else {
            return;
        };
        let Some(declarator) = declarations.statement(symbol, declaration.node) else {
            return;
        };
        let Some(init) = declarator.init else {
            return;
        };
        for read in std::iter::once(read).chain(second) {
            let reference = semantic.reference(read);
            if in_nested_code(semantic, reference.scope, declaration.scope) {
                self.nested_collapse_reads.insert(reference.node);
            }
        }
        // A function that moves to its use leaves its declarator, and a
        // binding that keeps a function from moving stays.
        if self.moved.declarators.contains(declaration.node)
            || self.moved.blockers.contains(declaration.node)
        {
            return;
        }
        let kind = match declarator.kind {
            VariableKind::Var => true,
            VariableKind::Let | VariableKind::Const => {
                !declarations.blocks_function(ast, info.name)
            }
            _ => false,
        };
        // A read in a function or a class is not a target. Such a
        // declarator stays and stops the earlier values that can call
        // the function, which would see the binding initialized.
        let nested = |read: ReferenceId| {
            in_nested_code(semantic, semantic.reference(read).scope, declaration.scope)
        };
        if nested(read) || second.is_some_and(nested) {
            return;
        }
        let movable = |read: ReferenceId| {
            let reference = semantic.reference(read);
            (reference.resolution() == NameResolution::Resolved(symbol)
                && reference.flags.is_read_only()
                && context.order.start(reference.node) >= declarator.extent.end)
                .then_some(reference.node)
        };
        // Constants are left to `reduce_vars`, and a local `typeof`
        // comparison may still name a binding with a primitive value.
        if !kind || Value::of(ast, init).is_some() {
            return;
        }
        let Some(read) = movable(read) else {
            return;
        };
        // A function stays out of a call annotated with
        // `/*@__NOINLINE__*/`, as it does for `reduce_funcs`.
        if (declarations.noinline.contains(read)
            || second.is_some_and(|second| {
                declarations
                    .noinline
                    .contains(semantic.reference(second).node)
            }))
            && matches!(
                ast.expr_data(folded(ast, context, init)),
                ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
            )
        {
            return;
        }
        match second {
            None => {
                self.collapse_reads.insert(declaration.node, read);
                collect_callable(ast, init, &mut self.collapse_functions);
            }
            Some(second) => {
                let Some(second) = movable(second) else {
                    return;
                };
                let order = context.order;
                let pair = if order.start(read) < order.start(second) {
                    (read, second)
                } else {
                    (second, read)
                };
                self.collapse_pairs.insert(declaration.node, pair);
                collect_callable(ast, init, &mut self.collapse_functions);
            }
        }
    }

    /// Collects uninitialized local `var` and `let` bindings declared once in
    /// a statement whose live uses are one read and one or more plain
    /// assignments in the same function. When conditional hoisting merges all
    /// writes into one, `collapse_vars` can drop both the assignment target
    /// and the declarator together.
    pub(super) fn collect_single_read_writes(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        if declarations.writes.is_empty() {
            return;
        }
        let semantic = context.semantic;
        let mut candidates = IdSet::default();
        let mut plain_writes = IdSet::default();
        for &(node, _) in &declarations.writes {
            let Some(id) = semantic.reference_of(node) else {
                continue;
            };
            if self.is_removed(id) {
                continue;
            }
            let reference = semantic.reference(id);
            if reference.flags.is_write()
                && !reference.flags.is_read()
                && let NameResolution::Resolved(symbol) = reference.resolution()
                && context.in_function.contains(symbol)
                && !self.removed_symbols.contains(symbol)
                && !self.inlined_symbols.contains(symbol)
            {
                candidates.insert(symbol);
                plain_writes.insert(node);
            }
        }
        let mut writes = Vec::new();
        for symbol in candidates.iter() {
            let info = semantic.symbol(symbol);
            if !info
                .flags
                .intersects(SymbolFlags::FUNCTION_SCOPED_VAR | SymbolFlags::BLOCK_SCOPED_VAR)
                || info.flags.contains(SymbolFlags::CONST_VAR)
                || matches!(
                    ast.get_wtf8(info.name).as_bytes(),
                    b"arguments" | b"__proto__"
                )
            {
                continue;
            }
            let mut iter = semantic.declarations(symbol);
            let (Some(declaration), None) = (iter.next(), iter.next()) else {
                continue;
            };
            let Some(declarator) = declarations.statement(symbol, declaration.node) else {
                continue;
            };
            if declarator.init.is_some()
                || self.moved.declarators.contains(declaration.node)
                || self.moved.blockers.contains(declaration.node)
            {
                continue;
            }
            match declarator.kind {
                VariableKind::Var => {}
                VariableKind::Let if !declarations.blocks_function(ast, info.name) => {}
                _ => continue,
            }
            writes.clear();
            let mut sole_read = None;
            let mut ok = true;
            for id in self.live_uses(semantic, symbol) {
                let reference = semantic.reference(id);
                if reference.resolution() != NameResolution::Resolved(symbol)
                    || in_nested_code(semantic, reference.scope, declaration.scope)
                {
                    ok = false;
                    break;
                }
                if reference.flags.is_read_only() {
                    if sole_read.is_some()
                        || declarations.noinline.contains(reference.node)
                        || context.order.start(reference.node) < declarator.extent.end
                    {
                        ok = false;
                        break;
                    }
                    sole_read = Some(reference.node);
                } else if reference.flags.is_write()
                    && !reference.flags.is_read()
                    && plain_writes.contains(reference.node)
                {
                    writes.push(reference.node);
                } else {
                    ok = false;
                    break;
                }
            }
            if ok
                && let Some(read) = sole_read
                && !writes.is_empty()
            {
                self.single_writes
                    .insert(symbol, declarator.node.node_id(), read, &writes);
            }
        }
    }

    /// Adds the functions that removed code leaves with one use as
    /// candidates to move.
    fn update_moved(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let mut moved = std::mem::take(&mut self.moved);
        moved.update(
            ast,
            context,
            declarations,
            &|symbol| {
                let mut uses = self.live_uses(context.semantic, symbol);
                match (uses.next(), uses.next()) {
                    (None, _) => LiveUses::None,
                    (Some(id), None) => LiveUses::One(id),
                    _ => LiveUses::Many,
                }
            },
            &|symbol| {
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

    fn is_removed(&self, id: ReferenceId) -> bool {
        self.removed_references.contains(id)
    }

    /// Whether `symbol` has uses outside removed code.
    #[inline]
    pub(super) fn is_used(&self, semantic: &Semantic<'_>, symbol: SymbolId) -> bool {
        let used = match self.live_uses.get(symbol.index()) {
            Some(&live) => live != 0,
            None => !semantic.uses(symbol).is_empty(),
        };
        debug_assert_eq!(used, self.live_uses(semantic, symbol).next().is_some());
        used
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

    /// Removes declarations without uses, and declarations whose uses are
    /// all in removed code or in the declaration itself, iterated to a fixed
    /// point. Each reference in removed code is visited once.
    fn remove_unused(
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
            self.unused_states = vec![UnusedState::None; len];
            for (symbol, extent) in trackable {
                let uses = semantic.uses(symbol);
                let write_only = self.write_only.contains(symbol);
                let has_outside = if self.removed_count == 0 {
                    uses.iter().any(|&id| {
                        let node = semantic.reference(id).node;
                        !extent.contains(order.extent(node))
                            && !(write_only && self.writes.contains_key(&node))
                    })
                } else {
                    uses.iter().any(|&id| {
                        if self.is_removed(id) {
                            return false;
                        }
                        let node = semantic.reference(id).node;
                        !extent.contains(order.extent(node))
                            && !(write_only && self.writes.contains_key(&node))
                    })
                };
                if has_outside {
                    self.unused_states[symbol.index()] = UnusedState::Lazy { extent, outside: 0 };
                } else {
                    self.unused_states[symbol.index()] = UnusedState::Pending;
                    self.pending.push(symbol);
                }
            }
        }

        let mut worklist = std::mem::take(&mut self.pending);
        worklist.append(&mut self.ready);
        let mut next_pending = Vec::new();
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
                self.remove_references(ast, context, container, &mut worklist);
            }
            if self.write_only.contains(symbol) {
                self.drop_writes(ast, context, symbol, &mut worklist);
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
    fn collect_write_only(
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
                self.writes.insert(node, write);
            }
        }
        for symbol in used_writes.iter() {
            self.write_only.remove(symbol);
        }
    }

    /// A fresh function can receive ordinary data properties when the built-in
    /// prototypes are pristine. Ignore these writes in the live use count, so
    /// removing an unused annotated call can also remove its function argument.
    fn collect_property_writes(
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
    fn pure_local_read(&self, ast: &Ast<'_>, context: &Context<'_, '_>, node: NodeId) -> bool {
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
            !super::is_global_var(semantic.scope(declaration.scope).kind, declaration.flags)
                && (!declaration
                    .flags
                    .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
                    || parameters_end(ast, semantic, context.order, declaration.scope)
                        .is_some_and(|end| end == 0 || context.order.start(node) >= end))
        })
    }

    /// Records the writes of the removed `symbol` in `dropped_writes`, and
    /// removes the reads that the traversal drops with the values of the
    /// live writes: all reads in a value without side effects, and the reads
    /// in the dropped parts of other values; see `dropped_parts`.
    fn drop_writes(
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
    fn remove_references(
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
    fn effects_container(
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
    fn remove_reference(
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
                if extent.contains(context.order.extent(node))
                    || write_only && self.writes.contains_key(&node)
                {
                    return;
                }
                // The count is taken when a use is first removed, after this one.
                let remaining = if outside == 0 {
                    semantic
                        .uses(target)
                        .iter()
                        .filter(|&&use_id| {
                            !self.removed_references.contains(use_id) && {
                                let node = semantic.reference(use_id).node;
                                !extent.contains(context.order.extent(node))
                                    && !(write_only && self.writes.contains_key(&node))
                            }
                        })
                        .count() as u32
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
    fn container(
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

    /// Collects the bindings declared once by a declarator that runs before
    /// every statement that follows it.
    fn collect_inline_candidates(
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
                declaration,
                declarator,
            );
        }
        self.finish_inline_candidates(context);
    }

    fn try_push_inline_candidate(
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
        let semantic = context.semantic;
        let name = semantic.symbol(symbol).name;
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
        if dominates && self.may_become_constant_init(ast, context, declarations, init) {
            self.inline_candidate_symbols.insert(symbol);
            self.inline_candidates.push(InlineCandidate {
                holder: var_holder,
                declarator: declarator.node,
                extent: declarator.extent,
                symbol,
                binding: declaration.node,
                scope: declaration.scope,
                init,
            });
        }
    }

    fn finish_inline_candidates(&mut self, context: &Context<'_, '_>) {
        // An initializer can read a binding inlined before it.
        self.inline_candidates
            .sort_unstable_by_key(|candidate| candidate.extent.start);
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
        for (index, &kind) in ast.node_kinds().raw.iter().enumerate() {
            if kind != NodeKind::BinaryExpression {
                continue;
            }
            let NodeKindData::BinaryExpression(binary) = ast.kind_data(NodeId::from_usize(index))
            else {
                unreachable!();
            };
            let operator = binary.operator(ast);
            if !matches!(
                operator,
                BinaryOperator::Equal
                    | BinaryOperator::NotEqual
                    | BinaryOperator::StrictEqual
                    | BinaryOperator::StrictNotEqual
            ) {
                continue;
            }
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
    /// code. Returns whether a binding was inlined.
    fn inline(
        &mut self,
        ast: &mut Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) -> bool {
        let semantic = context.semantic;
        let mut changed = false;
        let mut uses = Vec::new();
        let mut candidates = std::mem::take(&mut self.inline_candidates);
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
            let value = match self.eval::<true, true>(ast, context, declarations, init) {
                Eval::Constant(value) => value,
                Eval::Pending => {
                    candidates[write] = candidate;
                    write += 1;
                    continue;
                }
                Eval::Never => continue,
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
            if !live
                .iter()
                .all(|&id| semantic.reference(id).flags.is_read_only())
            {
                candidates[write] = candidate;
                write += 1;
                continue;
            }
            let name = (context.name_length)(ast, binding);
            // The declarator `a=value,` is removed.
            let limit = live.len() * name + name + cost + 2;
            if live.len().saturating_mul(cost) > limit {
                if !context.options.evaluate
                    || !reads_follow(ast, context, &self.moved, live, symbol, scope, extent)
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
            } else if !reads_follow(ast, context, &self.moved, live, symbol, scope, extent) {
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
            changed = true;
            for &id in live {
                let node = semantic.reference(id).node;
                self.inlined.insert(node, constant);
                self.inlined_set.insert(node);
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

    /// Decides the branches whose tests became constant, and removes the
    /// code that they skip. Returns whether a kept branch adds `var`
    /// declarations to the top level.
    fn decide_branches(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &mut Declarations,
    ) -> bool {
        if self.decided_with == self.inlined.len() + 1 {
            return false;
        }
        let fresh = self.decided_with == 0;
        let recheck_extents = std::mem::take(&mut self.recheck_extents);
        self.decided_with = self.inlined.len() + 1;
        if !fresh && self.pending_branches.is_empty() && recheck_extents.is_empty() {
            return false;
        }
        let mut decided = Vec::new();
        // The logical expressions left undecided in this round, split into
        // those that may still become constant and those that never will.
        // Branches are listed after their children, so an operand comes before
        // the expression that holds it.
        let mut undecided_pending = IdSet::default();
        let mut undecided_never =
            if (fresh || !recheck_extents.is_empty()) && !declarations.branches.is_empty() {
                IdSet::with_capacity(ast.node_count())
            } else {
                IdSet::default()
            };
        if fresh {
            let mut pending = Vec::new();
            for &(node, _) in &declarations.branches {
                match self.branch::<true>(
                    ast,
                    context,
                    declarations,
                    node,
                    &undecided_pending,
                    &undecided_never,
                ) {
                    BranchDecision::Pending => {
                        if ast.node_kind(node) == NodeKind::LogicalExpression {
                            undecided_pending.insert(node);
                        }
                        pending.push(node);
                    }
                    BranchDecision::Never => {
                        if ast.node_kind(node) == NodeKind::LogicalExpression {
                            undecided_never.insert(node);
                        }
                    }
                    BranchDecision::Decided { first, dead } => {
                        decided.push((node, first, dead));
                    }
                }
            }
            self.pending_branches = pending;
        } else if !recheck_extents.is_empty() {
            let mut existing = IdSet::default();
            for &node in &self.pending_branches {
                existing.insert(node);
            }
            let mut pending = Vec::new();
            for &(node, branch_start) in &declarations.branches {
                if !existing.contains(node)
                    && (self.branches_set.contains(node)
                        || !recheck_extents
                            .iter()
                            .any(|extent| extent.contains_start(branch_start)))
                {
                    continue;
                }
                match self.branch::<true>(
                    ast,
                    context,
                    declarations,
                    node,
                    &undecided_pending,
                    &undecided_never,
                ) {
                    BranchDecision::Pending => {
                        if ast.node_kind(node) == NodeKind::LogicalExpression {
                            undecided_pending.insert(node);
                        }
                        pending.push(node);
                    }
                    BranchDecision::Never => {
                        if ast.node_kind(node) == NodeKind::LogicalExpression {
                            undecided_never.insert(node);
                        }
                    }
                    BranchDecision::Decided { first, dead } => {
                        decided.push((node, first, dead));
                    }
                }
            }
            self.pending_branches = pending;
        } else {
            let mut pending = std::mem::take(&mut self.pending_branches);
            pending.retain(|&node| {
                match self.branch::<false>(
                    ast,
                    context,
                    declarations,
                    node,
                    &undecided_pending,
                    &undecided_never,
                ) {
                    BranchDecision::Pending => {
                        if ast.node_kind(node) == NodeKind::LogicalExpression {
                            undecided_pending.insert(node);
                        }
                        true
                    }
                    BranchDecision::Never => {
                        if ast.node_kind(node) == NodeKind::LogicalExpression {
                            undecided_never.insert(node);
                        }
                        false
                    }
                    BranchDecision::Decided { first, dead } => {
                        decided.push((node, first, dead));
                        false
                    }
                }
            });
            self.pending_branches = pending;
        }
        let mut joined = false;
        let mut ready = std::mem::take(&mut self.ready);
        for (node, first, dead) in decided {
            // The removed statement, and the `if` statement whose kept
            // branch can join the top level.
            let (removed, statement) = match ast.kind_data(node) {
                NodeKindData::IfStatement(statement) => (
                    if first {
                        statement.alternate(ast)
                    } else {
                        Some(statement.consequent(ast))
                    },
                    Some(Stmt::IfStatement(statement)),
                ),
                NodeKindData::WhileStatement(statement) => (Some(statement.body(ast)), None),
                NodeKindData::ForStatement(statement) => (Some(statement.body(ast)), None),
                _ => {
                    self.branches.insert(node, first);
                    self.branches_set.insert(node);
                    for skipped in dead.into_iter().flatten() {
                        self.remove_dead(ast, context, skipped, &mut ready);
                    }
                    continue;
                }
            };
            // A function declaration in a removed branch is hoisted, so
            // the traversal keeps the statement.
            if removed.is_some_and(|removed| hoists_function(ast, removed)) {
                continue;
            }
            self.branches.insert(node, first);
            if self.branches_set.insert(node) && statement.is_some() {
                self.decided_if_count += 1;
            }
            for skipped in dead.into_iter().flatten() {
                self.remove_dead(ast, context, skipped, &mut ready);
            }
            if let Some(statement) = statement
                && declarations.top_level_ifs.contains(node)
            {
                joined |= declarations.top_level_statement(ast, statement, &self.branches);
            }
        }
        self.ready = ready;
        joined
    }

    /// What the traversal does with the branch at `node`; see
    /// `Compressor::exit_branch`, `Compressor::conditional`, and
    /// `Compressor::logical`.
    /// `fresh` tells whether the branch is inspected for the first time.
    /// `undecided_pending` and `undecided_never` hold the logical expressions
    /// left undecided in this round.
    fn branch<const FRESH: bool>(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        node: NodeId,
        undecided_pending: &IdSet<NodeId>,
        undecided_never: &IdSet<NodeId>,
    ) -> BranchDecision {
        // A test that can never become constant is not inspected again.
        let test = |expr: Expr| {
            if FRESH {
                match self.eval::<false, false>(ast, context, declarations, expr) {
                    Eval::Constant(value) => value.to_boolean().ok_or(BranchDecision::Never),
                    Eval::Pending => Err(BranchDecision::Pending),
                    Eval::Never => Err(BranchDecision::Never),
                }
            } else {
                self.constant(ast, context, declarations, expr)
                    .and_then(Value::to_boolean)
                    .ok_or(BranchDecision::Pending)
            }
        };
        let (first, dead) = match ast.kind_data(node) {
            NodeKindData::IfStatement(statement) => {
                let test = match test(statement.test(ast)) {
                    Ok(test) => test,
                    Err(decision) => return decision,
                };
                let dead = if test {
                    statement.alternate(ast)
                } else {
                    Some(statement.consequent(ast))
                };
                let dead = dead.map(Skipped::Stmt);
                (test, [dead, None])
            }
            NodeKindData::WhileStatement(statement) => match test(statement.test(ast)) {
                Err(decision) => return decision,
                Ok(true) => return BranchDecision::Never,
                Ok(false) => (false, [Some(Skipped::Stmt(statement.body(ast))), None]),
            },
            NodeKindData::ForStatement(statement) => {
                // A lexical initializer is scoped to the loop.
                let lexical = statement.init(ast).is_some_and(|init| {
                    matches!(ast.for_statement_init_data(init),
                        ForStatementInitData::VariableDeclaration(declaration)
                            if declaration.kind(ast) != VariableKind::Var)
                });
                let Some(test_expr) = statement.test(ast).filter(|_| !lexical) else {
                    return BranchDecision::Never;
                };
                match test(test_expr) {
                    Err(decision) => return decision,
                    Ok(true) => return BranchDecision::Never,
                    Ok(false) => (
                        false,
                        [
                            Some(Skipped::Stmt(statement.body(ast))),
                            statement.update(ast).map(Skipped::Expr),
                        ],
                    ),
                }
            }
            NodeKindData::ConditionalExpression(conditional) => {
                let test = match test(conditional.test(ast)) {
                    Ok(test) => test,
                    Err(decision) => return decision,
                };
                let dead = if test {
                    conditional.alternate(ast)
                } else {
                    conditional.consequent(ast)
                };
                (test, [Some(Skipped::Expr(dead)), None])
            }
            NodeKindData::LogicalExpression(logical) => {
                // The value of an undecided logical expression is not
                // constant, so the chain `a || b || c` is not inspected again
                // for each operator.
                let left = skip_parentheses(ast, logical.left(ast));
                if undecided_never.contains(left.node_id()) {
                    return BranchDecision::Never;
                }
                if undecided_pending.contains(left.node_id()) {
                    return BranchDecision::Pending;
                }
                let keep_left = if FRESH {
                    match self.eval::<false, false>(ast, context, declarations, left) {
                        Eval::Constant(value) => {
                            let Some(keep) = keeps_left(logical.operator(ast), value) else {
                                return BranchDecision::Never;
                            };
                            keep
                        }
                        Eval::Pending => return BranchDecision::Pending,
                        Eval::Never => return BranchDecision::Never,
                    }
                } else {
                    let Some(keep) = self
                        .constant(ast, context, declarations, left)
                        .and_then(|left| keeps_left(logical.operator(ast), left))
                    else {
                        return BranchDecision::Pending;
                    };
                    keep
                };
                let dead = keep_left.then(|| Skipped::Expr(logical.right(ast)));
                (keep_left, [dead, None])
            }
            _ => return BranchDecision::Never,
        };
        BranchDecision::Decided { first, dead }
    }

    /// Records the statements that follow a `return`, `throw`, `break`, or
    /// `continue` in a statement list below the top level, and marks their
    /// references as removed. A statement that hoists a function stays, and
    /// so does one that declares a name that code outside the removed
    /// statements reads or writes, such as a function that stays: a `var`
    /// there holds `undefined`, and a lexical binding there is in its
    /// temporal dead zone. A name that code outside the program can see,
    /// such as a `var` in a block at the top level of a script, stays too.
    fn remove_unreachable(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        ready: &mut Vec<SymbolId>,
    ) {
        let lists = &declarations.statement_lists;
        // The AST and the semantic model stay fixed during reduction. Only a
        // newly decided `if` branch can change which statements always jump.
        if self.unreachable_branches.replace(self.decided_if_count) == Some(self.decided_if_count) {
            return;
        }
        let semantic = context.semantic;
        // Each unreachable statement, with the references in it.
        let mut candidates = Vec::new();
        for info in lists {
            let list = info.list;
            let len = list.len();
            if len <= 1 {
                continue;
            }
            let mut iter = list.iter();
            let mut found_jump = false;
            // The last statement has no statements after it.
            for _ in 0..len - 1 {
                let id = iter.next().unwrap();
                let statement = ast.get_node_in_sub_range(id);
                if always_jumps(ast, &self.branches, &self.branches_set, statement) {
                    found_jump = true;
                    break;
                }
            }
            if !found_jump {
                continue;
            }
            for id in iter {
                let statement = ast.get_node_in_sub_range(id);
                if !hoists_function(ast, statement) {
                    let mut references = References {
                        ast,
                        semantic,
                        found: Vec::new(),
                    };
                    statement.visit_with(&mut references);
                    let nodes = references
                        .found
                        .iter()
                        .map(|&id| semantic.reference(id).node)
                        .collect::<Vec<_>>();
                    candidates.push((statement, nodes));
                }
            }
        }
        if candidates.is_empty() {
            return;
        }
        // A use in another removed statement is not a use. A statement that
        // stays makes its uses count again, so this repeats until no more
        // statements stay.
        loop {
            let mut removed = IdSet::default();
            for (_, nodes) in &candidates {
                for &node in nodes {
                    removed.insert(node);
                }
            }
            let count = candidates.len();
            candidates.retain(|&(statement, _)| {
                !declares_used_outside(ast, context, declarations, statement, &removed)
            });
            if candidates.len() == count {
                break;
            }
        }
        for (statement, _) in candidates {
            self.unreachable.insert(statement.node_id());
            self.remove_dead(ast, context, Skipped::Stmt(statement), ready);
        }
    }

    /// Marks the references in skipped code as removed. The skipped code is
    /// walked by node, so a node elsewhere that shares a source span, as a
    /// clone from a transform does, stays a use.
    fn remove_dead(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        skipped: Skipped,
        ready: &mut Vec<SymbolId>,
    ) {
        let mut walker = DeadCode {
            ast,
            semantic: context.semantic,
            dead: &mut self.dead,
            references: Vec::new(),
        };
        match skipped {
            Skipped::Stmt(statement) => walker.visit_stmt(statement),
            Skipped::Expr(expr) => walker.visit_expr(expr),
        }
        let references = walker.references;
        for id in references {
            self.remove_reference(context, id, ready);
        }
    }

    /// Lazily checks the cheap shape preconditions for `symbol` being an
    /// inlinable local function declaration, without walking its body or uses.
    fn may_be_inlinable_function(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
    ) -> bool {
        if let Some(&cached) = self.inlinable_functions.borrow().get(&symbol) {
            return !matches!(cached, InlinableFn::No);
        }
        let state = match check_inlinable_function_shape(ast, context, declarations, symbol) {
            Some((function, params, value)) => InlinableFn::Maybe(function, params, value),
            None => InlinableFn::No,
        };
        self.inlinable_functions.borrow_mut().insert(symbol, state);
        !matches!(state, InlinableFn::No)
    }

    /// Lazily resolves whether `symbol` is an eligible read-only local function
    /// declaration of a function scope that only returns a value without rest
    /// parameters.
    fn inlinable_function(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
    ) -> Option<(FormalParameters, Expr)> {
        let state = match self.inlinable_functions.borrow().get(&symbol).copied() {
            Some(InlinableFn::Yes(params, value)) => return Some((params, value)),
            Some(InlinableFn::No) => return None,
            Some(InlinableFn::Maybe(function, params, value)) => Some((function, params, value)),
            None => check_inlinable_function_shape(ast, context, declarations, symbol),
        };
        let result = state.and_then(|(function, params, value)| {
            if context.not_read_only.contains(symbol) || iife::uses_function_context(ast, function)
            {
                None
            } else {
                Some((params, value))
            }
        });
        let cached = match result {
            Some((params, value)) => InlinableFn::Yes(params, value),
            None => InlinableFn::No,
        };
        self.inlinable_functions.borrow_mut().insert(symbol, cached);
        result
    }

    /// The value of a call that `inline` can replace with the value that its
    /// function returns, when the arguments are constants. The traversal
    /// replaces the call, or removes it with its binding, so the value is
    /// known before the traversal; see `iife`.
    fn call_constant<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        call: CallExpression,
        outer: Option<&FxHashMap<SymbolId, Value<'a>>>,
        depth: u8,
    ) -> Option<Value<'a>> {
        const MAX_CALL_CONSTANT_DEPTH: u8 = 4;
        if call.optional(ast) || depth >= MAX_CALL_CONSTANT_DEPTH {
            return None;
        }
        let callee = skip_parentheses(ast, call.callee(ast));
        let is_ident = match ast.expr_data(callee) {
            ExprData::IdentifierReference(_) => true,
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => false,
            _ => return None,
        };
        // Evaluate arguments first so calls with non-constant arguments reject
        // immediately without inspecting or resolving the callee.
        let arguments = call.arguments(ast);
        let arg_len = arguments.len();
        let mut small_args = [Value::Undefined; 4];
        let mut large_args = Vec::new();
        for (index, id) in arguments.iter().enumerate() {
            let ArgumentData::Expr(argument) = ast.argument_data(ast.get_node_in_sub_range(id))
            else {
                return None;
            };
            let val = self.constant_with(ast, context, declarations, argument, outer, depth)?;
            if arg_len <= 4 {
                small_args[index] = val;
            } else {
                large_args.push(val);
            }
        }
        let arg_values: &[Value<'a>] = if arg_len <= 4 {
            &small_args[..arg_len]
        } else {
            &large_args
        };
        let (params, value) = if is_ident {
            let semantic = context.semantic;
            let use_id = semantic.reference_of(callee.node_id())?;
            let NameResolution::Resolved(symbol) = semantic.reference(use_id).resolution() else {
                return None;
            };
            if let Some(inlinable) = self.inlinable_function(ast, context, declarations, symbol) {
                inlinable
            } else if self.moved.has_candidate_functions()
                && !semantic
                    .symbol(symbol)
                    .flags
                    .contains(SymbolFlags::FUNCTION)
                && self.moved.may_move(symbol)
                && let Some(func) = self.moved.candidate_function(use_id)
            {
                iife::inlinable(ast, func)?
            } else {
                return None;
            }
        } else {
            iife::inlinable(ast, callee)?
        };
        if !ast.comments().is_empty() && noinline(ast, ast.span(call.node_id())) {
            return None;
        }
        if params.rest(ast).is_some() {
            return None;
        }
        let items = params.items(ast);
        // A nested call also reads the parameters of the calls around it.
        let mut values = outer.cloned().unwrap_or_default();
        for (index, id) in items.iter().enumerate() {
            let item = ast.get_node_in_sub_range(id);
            let FormalParameterItemData::FormalParameter(parameter) =
                ast.formal_parameter_item_data(item)
            else {
                return None;
            };
            let FormalParameterPatternData::BindingIdentifier(binding) =
                ast.formal_parameter_pattern_data(parameter.pattern(ast))
            else {
                return None;
            };
            if parameter.initializer(ast).is_some() {
                return None;
            }
            let symbol = context.semantic.symbol_of(binding.node_id())?;
            let argument = arg_values.get(index).copied().unwrap_or(Value::Undefined);
            values.insert(symbol, argument);
        }
        let nested = (!values.is_empty()).then_some(&values);
        self.constant_with(ast, context, declarations, value, nested, depth + 1)
    }

    /// Whether `call` could evaluate to a constant in `call_constant` once
    /// more bindings are inlined or single-use functions move.
    fn call_may_become_constant(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        call: CallExpression,
    ) -> bool {
        if call.optional(ast) {
            return false;
        }
        let callee = skip_parentheses(ast, call.callee(ast));
        let is_ident = match ast.expr_data(callee) {
            ExprData::IdentifierReference(_) => true,
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => false,
            _ => return false,
        };
        if !call.arguments(ast).iter().all(|id| {
            let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(id)) else {
                return false;
            };
            self.may_become_constant_init(ast, context, declarations, arg)
        }) {
            return false;
        }
        if is_ident {
            let semantic = context.semantic;
            let Some(use_id) = semantic.reference_of(callee.node_id()) else {
                return false;
            };
            let NameResolution::Resolved(symbol) = semantic.reference(use_id).resolution() else {
                return false;
            };
            if self.may_be_inlinable_function(ast, context, declarations, symbol) {
                return true;
            }
            self.moved.has_may_move()
                && !semantic
                    .symbol(symbol)
                    .flags
                    .contains(SymbolFlags::FUNCTION)
                && self.moved.may_move(symbol)
        } else {
            iife::inlinable(ast, callee).is_some()
        }
    }

    /// Whether `expr` can ever evaluate to a constant in `Reduction::constant`,
    /// including calls to local inlinable functions or candidate moved functions.
    fn may_become_constant_init(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
    ) -> bool {
        let options = context.options;
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => self.may_become_constant_init(
                ast,
                context,
                declarations,
                parenthesized.expression(ast),
            ),
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::IdentifierReference(_) => true,
            ExprData::MemberExpression(_) => context.globals_set.contains(expr.node_id()),
            ExprData::UnaryExpression(unary) => {
                if unary.operator(ast) == UnaryOperator::Delete {
                    false
                } else if options.evaluate {
                    self.may_become_constant_init(ast, context, declarations, unary.argument(ast))
                } else {
                    Value::of(ast, expr).is_some()
                }
            }
            ExprData::BinaryExpression(binary) => {
                if matches!(
                    binary.operator(ast),
                    BinaryOperator::In | BinaryOperator::Instanceof
                ) {
                    false
                } else if options.evaluate {
                    self.may_become_constant_init(ast, context, declarations, binary.left(ast))
                        && self.may_become_constant_init(
                            ast,
                            context,
                            declarations,
                            binary.right(ast),
                        )
                } else {
                    Value::of(ast, expr).is_some()
                }
            }
            ExprData::LogicalExpression(logical) => {
                options.dead_code
                    && self.may_become_constant_init(ast, context, declarations, logical.left(ast))
            }
            ExprData::ConditionalExpression(conditional) => {
                options.dead_code
                    && self.may_become_constant_init(
                        ast,
                        context,
                        declarations,
                        conditional.test(ast),
                    )
            }
            ExprData::SequenceExpression(sequence) => {
                if !options.side_effects {
                    return false;
                }
                let mut items = sequence.expressions(ast).iter();
                let Some(last) = items.next_back() else {
                    return false;
                };
                !items.any(|id| may_have_side_effects(ast, ast.get_node_in_sub_range(id)))
                    && self.may_become_constant_init(
                        ast,
                        context,
                        declarations,
                        ast.get_node_in_sub_range(last),
                    )
            }
            ExprData::CallExpression(call) => {
                context.dropped_calls.contains(expr.node_id())
                    || options.inline
                        && self.call_may_become_constant(ast, context, declarations, call)
            }
            ExprData::ChainExpression(_) => context.dropped_calls.contains(expr.node_id()),
            ExprData::TemplateLiteral(template) => {
                if template.expressions(ast).is_empty() {
                    Value::of(ast, expr).is_some()
                } else {
                    options.evaluate
                        && template.expressions(ast).iter().all(|id| {
                            self.may_become_constant_init(
                                ast,
                                context,
                                declarations,
                                ast.get_node_in_sub_range(id),
                            )
                        })
                }
            }
            _ => false,
        }
    }

    #[inline]
    fn may_inline_identifier<const ALLOW_IIFE_PARAMS: bool>(
        &self,
        context: &Context<'_, '_>,
        node: NodeId,
    ) -> bool {
        let allow_params = ALLOW_IIFE_PARAMS && context.options.iife_params;
        if !self.has_inline_candidates && !allow_params {
            return false;
        }
        let semantic = context.semantic;
        let Some(id) = semantic.reference_of(node) else {
            return false;
        };
        let NameResolution::Resolved(symbol) = semantic.reference(id).resolution() else {
            return false;
        };
        self.inline_candidate_symbols.contains(symbol)
            || (allow_params
                && semantic
                    .symbol(symbol)
                    .flags
                    .contains(SymbolFlags::PARAMETER))
    }

    /// Evaluates `expr` in a single pass, reporting whether it is currently a
    /// constant, may become constant once more bindings are inlined, or can
    /// never become constant.
    fn eval<'a, const CALL_MAY_BECOME_CONSTANT: bool, const ALLOW_IIFE_PARAMS: bool>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
    ) -> Eval<'a> {
        let options = context.options;
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => self
                .eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS>(
                    ast,
                    context,
                    declarations,
                    parenthesized.expression(ast),
                ),
            ExprData::StringLiteral(literal) => {
                Eval::Constant(Value::String(ast.get_wtf8(literal.value(ast))))
            }
            ExprData::NumericLiteral(literal) => Eval::Constant(Value::Number(literal.value(ast))),
            ExprData::BigIntLiteral(_) => Eval::Constant(Value::BigInt),
            ExprData::BooleanLiteral(literal) => Eval::Constant(Value::Boolean(literal.value(ast))),
            ExprData::NullLiteral(_) => Eval::Constant(Value::Null),
            ExprData::IdentifierReference(_) => {
                let node = expr.node_id();
                if self.inlined_set.contains(node)
                    && let Some(constant) = self.inlined.get(&node)
                {
                    return Eval::Constant(constant.value(ast));
                }
                if context.globals_set.contains(node)
                    && let Some(constant) = context.globals.get(&node)
                {
                    return Eval::Constant(constant.value(ast));
                }
                let may_inline = if CALL_MAY_BECOME_CONSTANT {
                    self.may_inline_identifier::<ALLOW_IIFE_PARAMS>(context, node)
                } else {
                    self.inline_candidate_reads.contains(node)
                };
                if may_inline {
                    Eval::Pending
                } else {
                    Eval::Never
                }
            }
            ExprData::MemberExpression(_) => {
                if context.globals_set.contains(expr.node_id())
                    && let Some(constant) = context.globals.get(&expr.node_id())
                {
                    Eval::Constant(constant.value(ast))
                } else {
                    Eval::Never
                }
            }
            ExprData::UnaryExpression(unary) => {
                let operator = unary.operator(ast);
                if operator == UnaryOperator::Delete {
                    Eval::Never
                } else if options.evaluate {
                    match self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS>(
                        ast,
                        context,
                        declarations,
                        unary.argument(ast),
                    ) {
                        Eval::Constant(argument) => {
                            Value::unary(operator, argument).map_or(Eval::Never, Eval::Constant)
                        }
                        other => other,
                    }
                } else {
                    Value::of(ast, expr).map_or(Eval::Never, Eval::Constant)
                }
            }
            ExprData::BinaryExpression(binary) => {
                let operator = binary.operator(ast);
                if matches!(operator, BinaryOperator::In | BinaryOperator::Instanceof) {
                    Eval::Never
                } else if options.evaluate {
                    match self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS>(
                        ast,
                        context,
                        declarations,
                        binary.left(ast),
                    ) {
                        Eval::Never => Eval::Never,
                        Eval::Pending => {
                            if matches!(
                                self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS>(
                                    ast,
                                    context,
                                    declarations,
                                    binary.right(ast),
                                ),
                                Eval::Never
                            ) {
                                Eval::Never
                            } else {
                                Eval::Pending
                            }
                        }
                        Eval::Constant(left) => {
                            match self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS>(
                                ast,
                                context,
                                declarations,
                                binary.right(ast),
                            ) {
                                Eval::Constant(right) => Value::binary(ast, operator, left, right)
                                    .map_or(Eval::Never, Eval::Constant),
                                other => other,
                            }
                        }
                    }
                } else {
                    Value::of(ast, expr).map_or(Eval::Never, Eval::Constant)
                }
            }
            ExprData::LogicalExpression(logical) if options.dead_code => {
                match self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS>(
                    ast,
                    context,
                    declarations,
                    logical.left(ast),
                ) {
                    Eval::Constant(left) => match keeps_left(logical.operator(ast), left) {
                        Some(true) => Eval::Constant(left),
                        Some(false) => self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS>(
                            ast,
                            context,
                            declarations,
                            logical.right(ast),
                        ),
                        None => Eval::Never,
                    },
                    other => other,
                }
            }
            ExprData::ConditionalExpression(conditional) if options.dead_code => {
                match self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS>(
                    ast,
                    context,
                    declarations,
                    conditional.test(ast),
                ) {
                    Eval::Constant(test) => match test.to_boolean() {
                        Some(true) => self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS>(
                            ast,
                            context,
                            declarations,
                            conditional.consequent(ast),
                        ),
                        Some(false) => self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS>(
                            ast,
                            context,
                            declarations,
                            conditional.alternate(ast),
                        ),
                        None => Eval::Never,
                    },
                    other => other,
                }
            }
            ExprData::CallExpression(call) => {
                if context.dropped_calls.contains(expr.node_id()) {
                    Eval::Constant(Value::Undefined)
                } else if options.inline {
                    if let Some(value) =
                        self.call_constant(ast, context, declarations, call, None, 0)
                    {
                        Eval::Constant(value)
                    } else if CALL_MAY_BECOME_CONSTANT
                        && self.call_may_become_constant(ast, context, declarations, call)
                    {
                        Eval::Pending
                    } else {
                        Eval::Never
                    }
                } else {
                    Eval::Never
                }
            }
            ExprData::ChainExpression(_) => {
                if context.dropped_calls.contains(expr.node_id()) {
                    Eval::Constant(Value::Undefined)
                } else {
                    Eval::Never
                }
            }
            // A template that prints longer as a string is not inlined; see
            // `Compressor::compress_expr`.
            ExprData::TemplateLiteral(template) => {
                if !options.evaluate {
                    return Value::of(ast, expr).map_or(Eval::Never, Eval::Constant);
                }
                let mut saw_pending = false;
                let mut evaluated = 0usize;
                let value = |expr| {
                    evaluated += 1;
                    match self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS>(
                        ast,
                        context,
                        declarations,
                        expr,
                    ) {
                        Eval::Constant(value) => Some(value),
                        Eval::Pending => {
                            saw_pending = true;
                            None
                        }
                        Eval::Never => None,
                    }
                };
                let cost = |value| super::substitution_length(value, options.booleans);
                match Value::template(ast, template, value, cost) {
                    Some((value, length)) if !matches!(value, Value::String(text) if super::quoted_length(text) > length) => {
                        Eval::Constant(value)
                    }
                    None if saw_pending
                        && template.expressions(ast).iter().skip(evaluated).all(|id| {
                            !matches!(
                                self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS>(
                                    ast,
                                    context,
                                    declarations,
                                    ast.get_node_in_sub_range(id),
                                ),
                                Eval::Never
                            )
                        }) =>
                    {
                        Eval::Pending
                    }
                    _ => Eval::Never,
                }
            }
            ExprData::SequenceExpression(sequence) if options.side_effects => {
                let mut items = sequence.expressions(ast).iter();
                let Some(last) = items.next_back() else {
                    return Eval::Never;
                };
                if items.any(|id| may_have_side_effects(ast, ast.get_node_in_sub_range(id))) {
                    return Eval::Never;
                }
                self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS>(
                    ast,
                    context,
                    declarations,
                    ast.get_node_in_sub_range(last),
                )
            }
            _ => Eval::Never,
        }
    }

    /// The value of an initializer, as the traversal would compute it.
    fn constant<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
    ) -> Option<Value<'a>> {
        self.constant_with(ast, context, declarations, expr, None, 0)
    }

    /// The value of `expr`, where the reads of the symbols in `params` hold
    /// their values: the arguments of a call that `inline` can replace.
    fn constant_with<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
        params: Option<&FxHashMap<SymbolId, Value<'a>>>,
        depth: u8,
    ) -> Option<Value<'a>> {
        let options = context.options;
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => self.constant_with(
                ast,
                context,
                declarations,
                parenthesized.expression(ast),
                params,
                depth,
            ),
            ExprData::StringLiteral(literal) => {
                Some(Value::String(ast.get_wtf8(literal.value(ast))))
            }
            ExprData::NumericLiteral(literal) => Some(Value::Number(literal.value(ast))),
            ExprData::BigIntLiteral(_) => Some(Value::BigInt),
            ExprData::BooleanLiteral(literal) => Some(Value::Boolean(literal.value(ast))),
            ExprData::NullLiteral(_) => Some(Value::Null),
            ExprData::IdentifierReference(_) => {
                let node = expr.node_id();
                if let Some(params) = params
                    && let Some(id) = context.semantic.reference_of(node)
                    && let NameResolution::Resolved(symbol) =
                        context.semantic.reference(id).resolution()
                    && let Some(&value) = params.get(&symbol)
                {
                    return Some(value);
                }
                if self.inlined_set.contains(node)
                    && let Some(constant) = self.inlined.get(&node)
                {
                    return Some(constant.value(ast));
                }
                if context.globals_set.contains(node)
                    && let Some(constant) = context.globals.get(&node)
                {
                    return Some(constant.value(ast));
                }
                None
            }
            ExprData::MemberExpression(_) => {
                if context.globals_set.contains(expr.node_id()) {
                    context.globals.get(&expr.node_id()).map(|c| c.value(ast))
                } else {
                    None
                }
            }
            ExprData::UnaryExpression(unary) => {
                let operator = unary.operator(ast);
                if operator == UnaryOperator::Delete {
                    None
                } else if options.evaluate {
                    let argument = self.constant_with(
                        ast,
                        context,
                        declarations,
                        unary.argument(ast),
                        params,
                        depth,
                    )?;
                    Value::unary(operator, argument)
                } else {
                    Value::of(ast, expr)
                }
            }
            ExprData::BinaryExpression(binary) => {
                let operator = binary.operator(ast);
                if matches!(operator, BinaryOperator::In | BinaryOperator::Instanceof) {
                    None
                } else if options.evaluate {
                    let left = self.constant_with(
                        ast,
                        context,
                        declarations,
                        binary.left(ast),
                        params,
                        depth,
                    )?;
                    let right = self.constant_with(
                        ast,
                        context,
                        declarations,
                        binary.right(ast),
                        params,
                        depth,
                    )?;
                    Value::binary(ast, operator, left, right)
                } else {
                    Value::of(ast, expr)
                }
            }
            ExprData::LogicalExpression(logical) if options.dead_code => {
                let left = self.constant_with(
                    ast,
                    context,
                    declarations,
                    logical.left(ast),
                    params,
                    depth,
                )?;
                if keeps_left(logical.operator(ast), left)? {
                    Some(left)
                } else {
                    self.constant_with(
                        ast,
                        context,
                        declarations,
                        logical.right(ast),
                        params,
                        depth,
                    )
                }
            }
            ExprData::ConditionalExpression(conditional) if options.dead_code => {
                let test = self.constant_with(
                    ast,
                    context,
                    declarations,
                    conditional.test(ast),
                    params,
                    depth,
                )?;
                let kept = if test.to_boolean()? {
                    conditional.consequent(ast)
                } else {
                    conditional.alternate(ast)
                };
                self.constant_with(ast, context, declarations, kept, params, depth)
            }
            ExprData::CallExpression(_) | ExprData::ChainExpression(_)
                if context.dropped_calls.contains(expr.node_id()) =>
            {
                Some(Value::Undefined)
            }
            ExprData::CallExpression(call) if options.inline => {
                self.call_constant(ast, context, declarations, call, params, depth)
            }
            // A template that prints longer as a string is not inlined; see
            // `Compressor::compress_expr`.
            ExprData::TemplateLiteral(template) => {
                if !options.evaluate {
                    return Value::of(ast, expr);
                }
                let value =
                    |expr| self.constant_with(ast, context, declarations, expr, params, depth);
                let cost = |value| super::substitution_length(value, options.booleans);
                Value::template(ast, template, value, cost)
                    .filter(|(value, length)| {
                        !matches!(value, Value::String(text) if super::quoted_length(text) > *length)
                    })
                    .map(|(value, _)| value)
            }
            ExprData::SequenceExpression(sequence) if options.side_effects => {
                let mut items = sequence.expressions(ast).iter();
                let last = ast.get_node_in_sub_range(items.next_back()?);
                if items.any(|id| may_have_side_effects(ast, ast.get_node_in_sub_range(id))) {
                    return None;
                }
                self.constant_with(ast, context, declarations, last, params, depth)
            }
            _ => None,
        }
    }
}

/// Checks the cheap O(1) shape preconditions for `symbol` being an inlinable
/// local function declaration.
fn check_inlinable_function_shape(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    declarations: &Declarations,
    symbol: SymbolId,
) -> Option<(Function, FormalParameters, Expr)> {
    let semantic = context.semantic;
    let flags = semantic.symbol(symbol).flags;
    if !flags.contains(SymbolFlags::FUNCTION)
        || flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
        || !context.in_function.contains(symbol)
        || context.dynamic.contains(semantic, symbol)
    {
        return None;
    }
    let mut decls = semantic.declarations(symbol);
    let (Some(declaration), None) = (decls.next(), decls.next()) else {
        return None;
    };
    if !matches!(
        semantic.scope(declaration.scope).kind,
        ScopeKind::Function | ScopeKind::FunctionBody
    ) {
        return None;
    }
    let function = declarations.function(symbol, declaration.node)?;
    let body = function.body(ast);
    if body.body(ast).len() != 1
        || !body.directives(ast).is_empty()
        || function.generator(ast)
        || function.r#async(ast)
    {
        return None;
    }
    let value = iife::returned_value(ast, body)?;
    if !may_become_constant_body(ast, context, value) {
        return None;
    }
    let params = function.params(ast);
    if params.rest(ast).is_some()
        || !params.items(ast).iter().all(|id| {
            let FormalParameterItemData::FormalParameter(parameter) =
                ast.formal_parameter_item_data(ast.get_node_in_sub_range(id))
            else {
                return false;
            };
            parameter.initializer(ast).is_none()
                && matches!(
                    ast.formal_parameter_pattern_data(parameter.pattern(ast)),
                    FormalParameterPatternData::BindingIdentifier(_)
                )
        })
    {
        return None;
    }
    Some((function, params, value))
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
pub(super) fn keeps_heritage(ast: &Ast<'_>, semantic: &Semantic<'_>, class: Class) -> bool {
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
fn dropped_parts<'a>(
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

/// Finds the references in a subtree.
struct References<'a, 'b> {
    ast: &'b Ast<'a>,
    semantic: &'b Semantic<'a>,
    found: Vec<ReferenceId>,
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

/// Whether the value of `expr` can become constant when more bindings are
/// inlined, as `Reduction::constant` computes it. Reads of bindings can.
fn may_become_constant(ast: &Ast<'_>, context: &Context<'_, '_>, expr: Expr) -> bool {
    match ast.expr_data(expr) {
        ExprData::ParenthesizedExpression(parenthesized) => {
            may_become_constant(ast, context, parenthesized.expression(ast))
        }
        ExprData::IdentifierReference(_) => true,
        ExprData::MemberExpression(_) => context.globals_set.contains(expr.node_id()),
        ExprData::UnaryExpression(unary) => {
            unary.operator(ast) != UnaryOperator::Delete
                && may_become_constant(ast, context, unary.argument(ast))
        }
        ExprData::BinaryExpression(binary) => {
            may_become_constant(ast, context, binary.left(ast))
                && may_become_constant(ast, context, binary.right(ast))
        }
        ExprData::LogicalExpression(logical) => {
            may_become_constant(ast, context, logical.left(ast))
        }
        ExprData::ConditionalExpression(conditional) => {
            may_become_constant(ast, context, conditional.test(ast))
        }
        ExprData::SequenceExpression(sequence) => sequence
            .expressions(ast)
            .iter()
            .next_back()
            .is_some_and(|id| may_become_constant(ast, context, ast.get_node_in_sub_range(id))),
        ExprData::CallExpression(_) | ExprData::ChainExpression(_) => {
            context.dropped_calls.contains(expr.node_id())
        }
        ExprData::TemplateLiteral(template) => {
            context.options.evaluate
                && template
                    .expressions(ast)
                    .iter()
                    .all(|id| may_become_constant(ast, context, ast.get_node_in_sub_range(id)))
        }
        _ => Value::of(ast, expr).is_some(),
    }
}

/// Whether the returned value of an inlinable function can ever evaluate to a
/// constant in `Reduction::constant_with` for some constant parameter values.
fn may_become_constant_body(ast: &Ast<'_>, context: &Context<'_, '_>, expr: Expr) -> bool {
    let options = context.options;
    match ast.expr_data(expr) {
        ExprData::ParenthesizedExpression(parenthesized) => {
            may_become_constant_body(ast, context, parenthesized.expression(ast))
        }
        ExprData::StringLiteral(_)
        | ExprData::NumericLiteral(_)
        | ExprData::BigIntLiteral(_)
        | ExprData::BooleanLiteral(_)
        | ExprData::NullLiteral(_)
        | ExprData::IdentifierReference(_) => true,
        ExprData::MemberExpression(_) => context.globals_set.contains(expr.node_id()),
        ExprData::UnaryExpression(unary) => {
            if unary.operator(ast) == UnaryOperator::Delete {
                false
            } else if options.evaluate {
                may_become_constant_body(ast, context, unary.argument(ast))
            } else {
                Value::of(ast, expr).is_some()
            }
        }
        ExprData::BinaryExpression(binary) => {
            if matches!(
                binary.operator(ast),
                BinaryOperator::In | BinaryOperator::Instanceof
            ) {
                false
            } else if options.evaluate {
                may_become_constant_body(ast, context, binary.left(ast))
                    && may_become_constant_body(ast, context, binary.right(ast))
            } else {
                Value::of(ast, expr).is_some()
            }
        }
        ExprData::LogicalExpression(logical) => {
            options.dead_code && may_become_constant_body(ast, context, logical.left(ast))
        }
        ExprData::ConditionalExpression(conditional) => {
            options.dead_code && may_become_constant_body(ast, context, conditional.test(ast))
        }
        ExprData::SequenceExpression(sequence) => {
            options.side_effects
                && sequence
                    .expressions(ast)
                    .iter()
                    .next_back()
                    .is_some_and(|id| {
                        may_become_constant_body(ast, context, ast.get_node_in_sub_range(id))
                    })
        }
        ExprData::CallExpression(call) => {
            context.dropped_calls.contains(expr.node_id())
                || options.inline
                    && !call.optional(ast)
                    && matches!(
                        ast.expr_data(skip_parentheses(ast, call.callee(ast))),
                        ExprData::IdentifierReference(_)
                            | ExprData::Function(_)
                            | ExprData::ArrowFunctionExpression(_)
                    )
                    && call.arguments(ast).iter().all(|id| {
                        let ArgumentData::Expr(arg) =
                            ast.argument_data(ast.get_node_in_sub_range(id))
                        else {
                            return false;
                        };
                        may_become_constant_body(ast, context, arg)
                    })
        }
        ExprData::ChainExpression(_) => context.dropped_calls.contains(expr.node_id()),
        ExprData::TemplateLiteral(template) => {
            if !options.evaluate {
                Value::of(ast, expr).is_some()
            } else {
                template
                    .expressions(ast)
                    .iter()
                    .all(|id| may_become_constant_body(ast, context, ast.get_node_in_sub_range(id)))
            }
        }
        _ => false,
    }
}

/// Whether `statement` holds a function declaration outside the functions
/// in it, which is hoisted out of it. The traversal keeps a branch that
/// holds one. Expressions are not searched: a function declaration in one
/// is in a function or class of its own.
fn hoists_function(ast: &Ast<'_>, statement: Stmt) -> bool {
    let list = |list: SubRange<Stmt>| {
        list.iter()
            .any(|id| hoists_function(ast, ast.get_node_in_sub_range(id)))
    };
    match ast.stmt_data(statement) {
        StmtData::Declaration(declaration) => {
            matches!(ast.decl_data(declaration), DeclData::Function(_))
        }
        StmtData::BlockStatement(block) => list(block.body(ast)),
        StmtData::IfStatement(statement) => {
            hoists_function(ast, statement.consequent(ast))
                || statement
                    .alternate(ast)
                    .is_some_and(|alternate| hoists_function(ast, alternate))
        }
        StmtData::ForStatement(statement) => hoists_function(ast, statement.body(ast)),
        StmtData::ForInStatement(statement) => hoists_function(ast, statement.body(ast)),
        StmtData::ForOfStatement(statement) => hoists_function(ast, statement.body(ast)),
        StmtData::WhileStatement(statement) => hoists_function(ast, statement.body(ast)),
        StmtData::DoWhileStatement(statement) => hoists_function(ast, statement.body(ast)),
        StmtData::LabeledStatement(statement) => hoists_function(ast, statement.body(ast)),
        StmtData::WithStatement(statement) => hoists_function(ast, statement.body(ast)),
        StmtData::TryStatement(statement) => {
            list(statement.block(ast).body(ast))
                || statement
                    .handler(ast)
                    .is_some_and(|handler| list(handler.body(ast).body(ast)))
                || statement
                    .finalizer(ast)
                    .is_some_and(|finalizer| list(finalizer.body(ast)))
        }
        StmtData::SwitchStatement(statement) => statement
            .cases(ast)
            .iter()
            .any(|id| list(ast.get_node_in_sub_range(id).consequent(ast))),
        _ => false,
    }
}

/// Whether a logical expression evaluates to its left operand, whose value
/// is `left`, or `None` when that is unknown.
pub(super) fn keeps_left(operator: LogicalOperator, left: Value<'_>) -> Option<bool> {
    match operator {
        LogicalOperator::And => left.to_boolean().map(|value| !value),
        LogicalOperator::Or => left.to_boolean(),
        LogicalOperator::NullishCoalescing => Some(!matches!(left, Value::Undefined | Value::Null)),
    }
}

/// Whether every use of `symbol` is a read that runs after the
/// declarator at `declarator`: it follows the declarator in the tree, and
/// it is not in a function declaration hoisted above it. A read in a
/// function that only its single use can call runs after that use, which
/// counts when it is in the declaration scope.
pub(super) fn reads_follow(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    moved: &MovedFunctions,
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
        let mut position = order.start(reference.node);
        let mut current = reference.scope;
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
            // `var` in a block.
            if let NodeKindData::Function(function) = ast.kind_data(scope.node)
                && function.function_type(ast) == FunctionType::FunctionDeclaration
                && (parent == declaration_scope
                    || order
                        .extent(semantic.scope(parent).node)
                        .contains(declarator))
            {
                return false;
            }
            current = parent;
        }
        position >= declarator.end
    })
}

/// Classifies `symbol` if it is a local function declaration, class
/// declaration, or variable declared once with a single name.
fn removable_kind(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    declarations: &Declarations,
    symbol: SymbolId,
    info: Symbol,
) -> Option<RemovableKind> {
    if !context.in_function.contains(symbol) {
        return None;
    }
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
    let mut iter = semantic.declarations(symbol);
    let (Some(declaration), None) = (iter.next(), iter.next()) else {
        return None;
    };
    if flags.contains(SymbolFlags::FUNCTION) {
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
        let function = declarations.function(symbol, declaration.node)?;
        return (scope.node != function.node_id()).then(|| RemovableKind::Trackable {
            extent: context.order.extent(function.node_id()),
        });
    }
    if flags.contains(SymbolFlags::CLASS) {
        let class = declarations.class(symbol, declaration.node)?;
        return (!declarations.blocks_function(ast, info.name)).then(|| RemovableKind::Trackable {
            extent: context.order.extent(class.body(ast).node_id()),
        });
    }
    let declarator = declarations.declarator(symbol, declaration.node)?;
    let removable = match declarator.kind {
        VariableKind::Var => true,
        VariableKind::Let | VariableKind::Const => !declarations.blocks_function(ast, info.name),
        _ => false,
    };
    if !removable {
        return None;
    }
    if declarations
        .loop_heads
        .contains(declarator.holder.node_id())
    {
        Some(RemovableKind::LoopHead)
    } else {
        Some(RemovableKind::TrackableVar {
            declaration,
            declarator,
        })
    }
}

/// Whether `scope` is in a function, a class, or a class static block that
/// is nested in `declared`.
fn in_nested_code(semantic: &Semantic<'_>, scope: ScopeId, declared: ScopeId) -> bool {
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

/// Collects the references in skipped code, and records its statements,
/// expressions, and declarators in `dead`. Code recorded by an earlier walk
/// is not walked again.
struct DeadCode<'a, 'b> {
    ast: &'b Ast<'a>,
    semantic: &'b Semantic<'a>,
    dead: &'b mut IdSet<NodeId>,
    references: Vec<ReferenceId>,
}

impl<'a> Visit<'a> for DeadCode<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        if let Some(id) = self.semantic.reference_of(node.node_id()) {
            self.references.push(id);
        }
    }

    #[inline]
    fn visit_jsx_identifier(&mut self, node: JsxIdentifier) {
        if let Some(id) = self.semantic.reference_of(node.node_id()) {
            self.references.push(id);
        }
    }

    #[inline]
    fn visit_export_specifier(&mut self, node: ExportSpecifier) {
        if let Some(local) = node.local(self.ast).as_identifier_name(self.ast)
            && let Some(id) = self.semantic.reference_of(local.node_id())
        {
            self.references.push(id);
        }
    }

    fn visit_stmt(&mut self, node: Stmt) {
        if self.dead.insert(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    fn visit_expr(&mut self, node: Expr) {
        if self.dead.insert(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    fn visit_variable_declarator(&mut self, node: VariableDeclarator) {
        self.dead.insert(node.node_id());
        node.visit_children_with(self);
    }
}

/// Whether `statement` always ends with a `return`, `throw`, `break`, or
/// `continue`, so the statements after it in its list never run: a jump, a
/// block with one, or an `if` statement whose branches both always jump, or
/// whose constant or decided test runs a branch that always jumps; see
/// `Reduction::branches`. A labeled statement can end with a `break` that
/// targets it, so it does not count.
fn always_jumps(
    ast: &Ast<'_>,
    branches: &FxHashMap<NodeId, bool>,
    branches_set: &IdSet<NodeId>,
    statement: Stmt,
) -> bool {
    match ast.stmt_data(statement) {
        StmtData::ReturnStatement(_)
        | StmtData::ThrowStatement(_)
        | StmtData::BreakStatement(_)
        | StmtData::ContinueStatement(_) => true,
        StmtData::BlockStatement(block) => block
            .body(ast)
            .iter()
            .any(|id| always_jumps(ast, branches, branches_set, ast.get_node_in_sub_range(id))),
        StmtData::IfStatement(statement) => {
            let node = statement.node_id();
            if branches_set.contains(node) {
                if branches[&node] {
                    always_jumps(ast, branches, branches_set, statement.consequent(ast))
                } else {
                    statement.alternate(ast).is_some_and(|alternate| {
                        always_jumps(ast, branches, branches_set, alternate)
                    })
                }
            } else {
                // An `if` without an `else` whose test is constant true was already
                // recorded in `branches` by `decide_branches`.
                let Some(alternate) = statement.alternate(ast) else {
                    return false;
                };
                match Value::of(ast, statement.test(ast)).and_then(Value::to_boolean) {
                    Some(true) => {
                        always_jumps(ast, branches, branches_set, statement.consequent(ast))
                    }
                    Some(false) => always_jumps(ast, branches, branches_set, alternate),
                    None => {
                        always_jumps(ast, branches, branches_set, alternate)
                            && always_jumps(ast, branches, branches_set, statement.consequent(ast))
                    }
                }
            }
        }
        StmtData::SwitchStatement(switch) => {
            let Some(disc_val) = Value::of(ast, switch.discriminant(ast)) else {
                return false;
            };
            if disc_val == Value::BigInt {
                return false;
            }
            let cases: Vec<_> = switch
                .cases(ast)
                .iter()
                .map(|id| ast.get_node_in_sub_range(id))
                .collect();
            let mut matched = None;
            let mut default_idx = None;
            for (idx, &case) in cases.iter().enumerate() {
                match case.test(ast) {
                    None => default_idx = Some(idx),
                    Some(test) => {
                        let Some(test_val) = Value::of(ast, test) else {
                            return false;
                        };
                        let Some(eq) = super::values_strict_eq(disc_val, test_val) else {
                            return false;
                        };
                        if eq {
                            matched = Some(idx);
                            break;
                        }
                    }
                }
            }
            let Some(start) = matched.or(default_idx) else {
                return false;
            };
            for &case in cases.iter().skip(start) {
                for id in case.consequent(ast).iter() {
                    let stmt = ast.get_node_in_sub_range(id);
                    if super::tails::stmt_has_unlabeled_switch_break(ast, stmt) {
                        return false;
                    }
                    if always_jumps(ast, branches, branches_set, stmt) {
                        return true;
                    }
                }
            }
            false
        }
        _ => false,
    }
}

/// Whether `statement` declares a name that a reference outside the
/// `removed` statements reads or writes, that code outside the program can
/// see, or that dynamic lookup can see.
fn declares_used_outside(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    declarations: &Declarations,
    statement: Stmt,
    removed: &IdSet<NodeId>,
) -> bool {
    struct Bindings<'a, 'b> {
        ast: &'b Ast<'a>,
        semantic: &'b Semantic<'a>,
        declarations: &'b Declarations,
        dynamic: &'b DynamicScopes,
        in_function: &'b IdSet<SymbolId>,
        removed: &'b IdSet<NodeId>,
        found: bool,
    }
    impl<'a> Visit<'a> for Bindings<'a, '_> {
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
        fn visit_binding_identifier(&mut self, binding: BindingIdentifier) {
            if self.found {
                return;
            }
            let Some(symbol) = self.semantic.symbol_of(binding.node_id()) else {
                return;
            };
            let info = self.semantic.symbol(symbol);
            let blocks_annex_b = !info.flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR)
                && self.declarations.blocks_function(self.ast, info.name);
            self.found = blocks_annex_b
                || self.dynamic.contains(self.semantic, symbol)
                || !self.in_function.contains(symbol)
                || self
                    .semantic
                    .uses(symbol)
                    .iter()
                    .any(|id| !self.removed.contains(self.semantic.reference(*id).node));
        }
    }
    let mut finder = Bindings {
        ast,
        semantic: context.semantic,
        declarations,
        dynamic: context.dynamic,
        in_function: context.in_function,
        removed,
        found: false,
    };
    statement.visit_with(&mut finder);
    finder.found
}

fn record_trimmed_len(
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

fn merge_trimmed_args(
    trimmed_args: &mut FxHashMap<NodeId, parameters::TrimmedArgs>,
    prelim: FxHashMap<NodeId, parameters::TrimmedArgs>,
) {
    for (call_node, entry) in prelim {
        record_trimmed_len(trimmed_args, call_node, entry.len);
    }
}

/// Whether every parameter in `params` is a simple non-dynamic identifier
/// without a default initializer or rest parameter.
fn simple_params(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    dynamic: Option<&DynamicScopes>,
    params: FormalParameters,
) -> bool {
    if params.rest(ast).is_some() {
        return false;
    }
    params.items(ast).iter().all(|id| {
        let FormalParameterItemData::FormalParameter(parameter) =
            ast.formal_parameter_item_data(ast.get_node_in_sub_range(id))
        else {
            return false;
        };
        if parameter.initializer(ast).is_some() {
            return false;
        }
        let FormalParameterPatternData::BindingIdentifier(binding) =
            ast.formal_parameter_pattern_data(parameter.pattern(ast))
        else {
            return false;
        };
        semantic.symbol_of(binding.node_id()).is_some_and(|symbol| {
            !dynamic.is_some_and(|dynamic| dynamic.contains(semantic, symbol))
        })
    })
}

/// Classifies a single-return function's returned expression as a parameter
/// forward (`WrapperKind::Param`) or an expression that may fold to a constant
/// (`WrapperKind::Expr`).
fn classify_wrapper_value(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    params: FormalParameters,
    value: Expr,
) -> WrapperKind {
    if matches!(ast.expr_data(value), ExprData::IdentifierReference(_))
        && let Some(ref_id) = semantic.reference_of(value.node_id())
        && let NameResolution::Resolved(symbol) = semantic.reference(ref_id).resolution()
    {
        let mut decls = semantic.declarations(symbol);
        if let (Some(decl), None) = (decls.next(), decls.next()) {
            for (index, id) in params.items(ast).iter().enumerate() {
                if let FormalParameterItemData::FormalParameter(parameter) =
                    ast.formal_parameter_item_data(ast.get_node_in_sub_range(id))
                    && let FormalParameterPatternData::BindingIdentifier(binding) =
                        ast.formal_parameter_pattern_data(parameter.pattern(ast))
                    && binding.node_id() == decl.node
                {
                    return WrapperKind::Param(index);
                }
            }
        }
    }
    WrapperKind::Expr(value)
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
    use swc_next_ecma_codegen::{Options as GeneratorOptions, generate};
    use swc_next_ecma_parser::{CommentMode, NoTokenParserConfig, Options, Parser};

    use crate::{CompressOptions, Minifier, MinifierOptions};

    fn compress(source: &str, source_type: SourceType, options: CompressOptions) -> String {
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
                    compress: Some(options.clone()),
                    mangle: None,
                },
            );
            generate(
                &ast,
                GeneratorOptions {
                    minify: true,
                    comments: false,
                    ..GeneratorOptions::default()
                },
            )
            .code
        };
        let output = run(source);
        assert_eq!(run(&output), output);
        output
    }

    #[test]
    fn dropped_parts_soundness() {
        let keep_classes = CompressOptions {
            keep_class_names: true,
            ..CompressOptions::default()
        };

        let kept_obj = compress(
            "function outer(log, get) { var x = get(); var u = { a: x, b: x, MyClass: class { static { log(this.name); } } }; }",
            SourceType::Script,
            keep_classes,
        );
        assert!(kept_obj.contains("var x=get()") && kept_obj.contains("a:x,b:x"));
    }

    #[test]
    fn unreachable_annex_b_and_globals() {
        let annex_b = compress(
            "function f() { L: { { function g() { return 1; } } break L; let g; } return typeof g; }",
            SourceType::Script,
            CompressOptions::default(),
        );
        assert!(annex_b.contains("let g"));

        let top_level = CompressOptions {
            top_level: true,
            ..CompressOptions::default()
        };
        let global_var = compress(
            "var x; var u = x; console.log(x);",
            SourceType::Script,
            top_level,
        );
        assert!(global_var.contains("x,console.log(x)"));

        let escaped_object = compress(
            "function f(log) { const O = globalThis.Object; Reflect.defineProperty(O, 'x', { get() { log.push('g'); return 1; } }); const a = (log.push('a'), 2); Object.x; return a; }",
            SourceType::Script,
            CompressOptions::default(),
        );
        assert!(escaped_object.contains("a=(log.push(\"a\"),2)"));
    }

    #[test]
    fn option_gating_and_function_body_scope() {
        let no_reduce_funcs = CompressOptions {
            reduce_funcs: false,
            ..CompressOptions::default()
        };

        let wrapper = compress(
            "function o() { function id(a) { return a; } return [id(1), id(2)]; }",
            SourceType::Script,
            no_reduce_funcs.clone(),
        );
        assert_eq!(wrapper, "function o(){return[1,2]}");

        let trimmed = compress(
            "function o(x) { function f(a) { return a; } return [f(x, 123), f(x, 456)]; }",
            SourceType::Script,
            no_reduce_funcs,
        );
        assert!(!trimmed.contains("123") && !trimmed.contains("456"));

        let default_param_unused = compress(
            "function outer(x = 1) { function unused() {} return x; }",
            SourceType::Script,
            CompressOptions::default(),
        );
        assert_eq!(default_param_unused, "function outer(x=1){return x}");
    }
}
