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

use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_ecma_ast::{
    ArgumentData, ArrayPattern, ArrowFunctionBodyData, ArrowFunctionExpression,
    AssignmentExpression, AssignmentOperator, AssignmentPattern, AssignmentTargetData, Ast,
    AstWtf8, BinaryExpression, BinaryOperator, BindingIdentifier, BindingPattern,
    BindingPatternData, BindingProperty, BindingRestElement, BlockStatement, CallExpression,
    CatchClause, Class, ClassBody, ClassType, CommentKind, ConditionalExpression, DeclData,
    Decorator, DoWhileStatement, ExportDefaultDeclaration, ExportNamedDeclaration, ExportSpecifier,
    Expr, ExprData, ExpressionStatement, ForInStatement, ForOfStatement, ForStatement,
    ForStatementInitData, ForStatementLeft, ForStatementLeftData, FormalParameterItemData,
    FormalParameterPatternData, FormalParameters, Function, FunctionBody, FunctionType,
    IdentifierReference, IfStatement, JsxIdentifier, LabeledStatement, LogicalExpression,
    LogicalOperator, MemberExpression, NewExpression, NodeId, NodeKind, NodeKindData,
    ObjectPropertyKindData, PrivateIdentifier, Program, PropertyKeyData, ReturnStatement, ScopeId,
    SequenceExpression, SimpleAssignmentTargetData, StaticBlock, Stmt, StmtData, SubRange,
    SwitchCase, SwitchStatement, SymbolId, TryStatement, UnaryExpression, UnaryOperator,
    UpdateExpression, VariableDeclaration, VariableDeclarator, VariableKind, Visit, VisitWith,
    WhileStatement, WithStatement,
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
    inline::{LiveUses, MovedFunctions, folded, noinline, pure_annotation},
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
    /// Bindings whose declarations the traversal removes.
    pub(super) removed: IdSet<NodeId>,
    /// Names of the removed function declarations.
    pub(super) functions: IdSet<NodeId>,
    /// Eligible read-only local function declarations of a function scope that
    /// only return a value without rest parameters, by symbol; see
    /// `call_constant`.
    inlinable_functions: FxHashMap<SymbolId, (FormalParameters, Expr)>,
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
    /// Whether each reference is in removed code, by index.
    removed_references: Vec<bool>,
    /// Number of references in removed code.
    removed_count: usize,
    /// Symbols that lost a use since `update_moved` last ran, or `None`
    /// when any symbol may have lost one.
    lost_uses: Option<IdSet<SymbolId>>,
    /// All references, by tree position, collected when code is first
    /// removed or moved functions are checked for shadowing.
    references: Vec<(u32, ReferenceId)>,
    /// Trackable symbols with no live uses outside their declaration extent
    /// whose containers are not ready yet (e.g. initializers that may become
    /// constant, or declarators with side effects kept for `extracted`).
    pending: Vec<SymbolId>,
    /// Symbols whose live outside uses reached zero outside `remove_unused`.
    ready: Vec<SymbolId>,
    /// Bindings that may be inlined, in tree order.
    inline_candidates: Vec<InlineCandidate>,
    /// Reads that an equality comparison with a constant holds, as `a` in
    /// `a === "b"`, with the operator and the constant. Inlining a constant
    /// that folds the comparison there costs nothing; see `inline`.
    compared_reads: FxHashMap<NodeId, (BinaryOperator, Expr)>,
    /// Single-use functions that move to their use.
    pub(super) moved: MovedFunctions,
    /// Branches whose tests are constant, by the node of the `if`, `while`,
    /// or `for` statement, or the conditional or logical expression, with
    /// whether the traversal keeps the first branch: the consequent, the
    /// loop body, or the left operand.
    pub(super) branches: FxHashMap<NodeId, bool>,
    /// Statements that follow a `return`, `throw`, `break`, or `continue`
    /// in their list, which the traversal removes; see
    /// `remove_unreachable`.
    pub(super) unreachable: IdSet<NodeId>,
    /// Number of decided branches when statement lists were last checked for jumps.
    unreachable_branches: Option<usize>,
    /// Branches whose tests are not constant yet.
    pending_branches: Vec<NodeId>,
    /// The statements and expressions in code that the decided branches
    /// skip, and the declarators in it.
    dead: IdSet<NodeId>,
    /// The number of inlined reads when branches were last decided, plus
    /// one. Tests read only constants, so they change only with new ones.
    decided_with: usize,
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
    /// A declaration that can be removed or extracted, with the maximum
    /// extent whose references its removal drops.
    Trackable { extent: Extent, is_var: bool },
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
    /// Nested statement lists with at least two statements, in tree order, for
    /// unreachable-code analysis.
    statement_lists: Vec<SubRange<Stmt>>,
    /// Per-symbol tagged index into `declarator_list`, `function_list`, or
    /// `class_list`, or `DECL_OVERFLOW` when a symbol has multiple declarations
    /// and falls back to the `overflow_*` maps.
    symbol_decls: Vec<u32>,
    /// Single-symbol declarators, referenced by `symbol_decls`.
    declarator_list: Vec<(NodeId, Declarator)>,
    /// Single-symbol function declarations, referenced by `symbol_decls`.
    /// Entries spilled into `overflow_functions` become `None`.
    function_list: Vec<(NodeId, Option<Function>)>,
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
    /// expressions, whose tests may become constant.
    pub(super) branches: Vec<NodeId>,
    /// Calls with `/* #__PURE__ */` annotations whose values expression
    /// statements leave unused. The traversal keeps only their arguments.
    unused_calls: Vec<Expr>,
    /// References that are the callee of a call that is not optional.
    pub(super) callees: IdSet<NodeId>,
    /// The calls whose callee is a reference, optional or not, with their
    /// callees.
    callee_calls: Vec<(NodeId, NodeId)>,
    /// Non-optional calls whose callee is a sequence ending in a reference,
    /// with that trailing reference.
    sequence_callee_calls: Vec<(NodeId, NodeId)>,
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
    pub(super) iife_calls: Vec<NodeId>,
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
    /// `IdentifierReference` nodes in non-escaping positions for
    /// `collapse::Builder` (an unwritten member object, a call or `new`
    /// callee, a `typeof` operand, or a binary operand).
    pub(super) safe_global_reads: IdSet<NodeId>,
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

/// Walks the tree for `Declarations::scan`.
struct Scan<'a, 'b> {
    ast: &'b Ast<'a>,
    semantic: &'b Semantic<'a>,
    order: TreeOrder,
    flags: u16,
    top_level_state: TopLevelState,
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

    #[inline]
    fn visit_safe_global_expr(&mut self, expr: Expr) {
        let ast = self.ast;
        let id = expr.node_id();
        match ast.node_kind(id) {
            NodeKind::IdentifierReference => {
                self.order.leaf(id);
                if self.flag(SCAN_TRACK_GLOBALS) {
                    self.declarations.safe_global_reads.insert(id);
                }
            }
            NodeKind::NumericLiteral
            | NodeKind::StringLiteral
            | NodeKind::BooleanLiteral
            | NodeKind::NullLiteral
            | NodeKind::ThisExpression => {}
            NodeKind::ParenthesizedExpression => {
                expr.visit_with(self);
                if self.flag(SCAN_TRACK_GLOBALS) {
                    self.declarations.mark_safe_global(ast, expr);
                }
            }
            _ => {
                expr.visit_with(self);
            }
        }
    }

    #[inline]
    fn visit_assignment_inner(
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
                right.visit_with(self);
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
                self.visit_member_expression(member);
                right.visit_with(self);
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
                left.visit_with(self);
                right.visit_with(self);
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
            if let PropertyKeyData::IdentifierName(name) =
                ast.property_key_data(member.property(ast))
                && let Some(index) =
                    super::collapse::stable_global_index(ast.get_utf8(name.name(ast)).as_bytes())
            {
                self.declarations.patched_globals |= 1 << index;
            }
            if object_kind == NodeKind::IdentifierReference {
                self.declarations.safe_global_reads.remove(object_id);
            } else if let ExprData::MemberExpression(object) = ast.expr_data(object)
                && let PropertyKeyData::IdentifierName(name) =
                    ast.property_key_data(object.property(ast))
                && let Some(index) =
                    super::collapse::stable_global_index(ast.get_utf8(name.name(ast)).as_bytes())
            {
                self.declarations.patched_globals |= 1 << index;
            }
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
                if self.flag(SCAN_REDUCE_FUNCS) {
                    if !call.optional(ast) {
                        self.declarations.callees.insert(callee_id);
                    }
                    self.declarations.callee_calls.push((callee_id, node));
                }
            }
            NodeKind::Function | NodeKind::ArrowFunctionExpression => {
                self.declarations.iife_calls.push(node);
            }
            NodeKind::SequenceExpression => {
                if self.flag(SCAN_REDUCE_FUNCS) && !call.optional(ast) {
                    let mut tail = callee;
                    while let ExprData::SequenceExpression(seq) = ast.expr_data(tail) {
                        let Some(last) = seq.expressions(ast).iter().next_back() else {
                            break;
                        };
                        tail = unwrap_parens(ast, ast.get_node_in_sub_range(last));
                    }
                    let tail_id = tail.node_id();
                    if ast.node_kind(tail_id) == NodeKind::IdentifierReference {
                        self.declarations
                            .sequence_callee_calls
                            .push((tail_id, node));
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
}

impl<'a> Visit<'a> for Scan<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    #[inline]
    fn ast(&self) -> &Ast<'a> {
        self.ast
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

    fn visit_program(&mut self, program: Program) {
        let start = self.order.tick();
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::TopLevel;
        program.visit_children_with(self);
        self.top_level_state = saved;
        self.order.finish(program.node_id(), start);
    }

    fn visit_function_body(&mut self, body: FunctionBody) {
        let start = self.order.tick();
        let stmts = body.body(self.ast);
        if self.flag(SCAN_STATEMENT_LISTS) && stmts.len() >= 2 {
            self.declarations.statement_lists.push(stmts);
        }
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::TopLevel;
        body.visit_children_with(self);
        self.top_level_state = saved;
        self.order.finish(body.node_id(), start);
    }

    fn visit_block_statement(&mut self, block: BlockStatement) {
        let start = self.order.tick();
        let body = block.body(self.ast);
        if self.flag(SCAN_STATEMENT_LISTS) && body.len() >= 2 {
            self.declarations.statement_lists.push(body);
        }
        block.visit_children_with(self);
        self.order.finish(block.node_id(), start);
    }

    fn visit_static_block(&mut self, block: StaticBlock) {
        let start = self.order.tick();
        let body = block.body(self.ast);
        if self.flag(SCAN_STATEMENT_LISTS) && body.len() >= 2 {
            self.declarations.statement_lists.push(body);
        }
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        block.visit_children_with(self);
        self.top_level_state = saved;
        self.order.finish(block.node_id(), start);
    }

    fn visit_switch_statement(&mut self, statement: SwitchStatement) {
        let start = self.order.tick();
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        statement.visit_children_with(self);
        self.top_level_state = saved;
        self.order.finish(statement.node_id(), start);
    }

    fn visit_switch_case(&mut self, case: SwitchCase) {
        let consequent = case.consequent(self.ast);
        if self.flag(SCAN_STATEMENT_LISTS) && consequent.len() >= 2 {
            self.declarations.statement_lists.push(consequent);
        }
        case.visit_children_with(self);
    }

    fn visit_try_statement(&mut self, statement: TryStatement) {
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        statement.visit_children_with(self);
        self.top_level_state = saved;
    }

    fn visit_labeled_statement(&mut self, statement: LabeledStatement) {
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        statement.visit_children_with(self);
        self.top_level_state = saved;
    }

    fn visit_with_statement(&mut self, statement: WithStatement) {
        let start = self.order.tick();
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        statement.visit_children_with(self);
        self.top_level_state = saved;
        self.order.finish(statement.node_id(), start);
    }

    fn visit_export_named_declaration(&mut self, decl: ExportNamedDeclaration) {
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        decl.visit_children_with(self);
        self.top_level_state = saved;
    }

    fn visit_catch_clause(&mut self, catch: CatchClause) {
        let ast = self.ast;
        let start = self.order.tick();
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        if let Some(param) = catch.param(ast) {
            if ast.node_kind(param.node_id()) == NodeKind::BindingIdentifier {
                self.order.leaf(param.node_id());
            } else {
                let param_start = self.order.tick();
                param.visit_with(self);
                self.order.finish(param.node_id(), param_start);
            }
        }
        catch.body(ast).visit_with(self);
        self.top_level_state = saved;
        self.order.finish(catch.node_id(), start);
    }

    fn visit_formal_parameters(&mut self, params: FormalParameters) {
        let start = self.order.tick();
        params.visit_children_with(self);
        self.order.finish(params.node_id(), start);
    }

    fn visit_function(&mut self, function: Function) {
        let start = self.order.tick();
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        function.visit_children_with(self);
        self.top_level_state = saved;
        let ast = self.ast;
        if function.function_type(ast) == FunctionType::FunctionDeclaration
            && let Some(binding) = function.id(ast)
        {
            let binding_id = binding.node_id();
            self.declarations.record_function(
                self.semantic.symbol_of(binding_id),
                binding_id,
                function,
            );
        }
        self.order.finish(function.node_id(), start);
    }

    fn visit_arrow_function_expression(&mut self, arrow: ArrowFunctionExpression) {
        let start = self.order.tick();
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        arrow.visit_children_with(self);
        self.top_level_state = saved;
        if self.flag(SCAN_INLINE)
            && let ArrowFunctionBodyData::Expr(expr) =
                self.ast.arrow_function_body_data(arrow.body(self.ast))
        {
            maybe_collect_callable(self.ast, expr, &mut self.declarations.inline_candidates);
        }
        self.order.finish(arrow.node_id(), start);
    }

    fn visit_class(&mut self, class: Class) {
        let start = self.order.tick();
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        class.visit_children_with(self);
        self.top_level_state = saved;
        let ast = self.ast;
        if class.class_type(ast) == ClassType::ClassDeclaration
            && let Some(binding) = class.id(ast)
        {
            let binding_id = binding.node_id();
            self.declarations
                .record_class(self.semantic.symbol_of(binding_id), binding_id, class);
        }
        self.order.finish(class.node_id(), start);
    }

    fn visit_class_body(&mut self, body: ClassBody) {
        let start = self.order.tick();
        body.visit_children_with(self);
        self.order.finish(body.node_id(), start);
    }

    fn visit_export_default_declaration(&mut self, decl: ExportDefaultDeclaration) {
        let start = self.order.tick();
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        decl.visit_children_with(self);
        self.top_level_state = saved;
        self.order.finish(decl.node_id(), start);
    }

    fn visit_decorator(&mut self, decorator: Decorator) {
        let start = self.order.tick();
        decorator.visit_children_with(self);
        self.order.finish(decorator.node_id(), start);
    }

    fn visit_expression_statement(&mut self, statement: ExpressionStatement) {
        let ast = self.ast;
        let expr = statement.expression(ast);
        match ast.node_kind(expr.node_id()) {
            NodeKind::AssignmentExpression => {
                let ExprData::AssignmentExpression(assignment) = ast.expr_data(expr) else {
                    unreachable!();
                };
                self.visit_assignment_inner(assignment, true);
            }
            NodeKind::CallExpression => {
                let ExprData::CallExpression(call) = ast.expr_data(expr) else {
                    unreachable!();
                };
                self.visit_call_expression(call);
                if self.flag(SCAN_PURE) {
                    self.declarations.unused_calls(ast, expr);
                }
            }
            NodeKind::SequenceExpression | NodeKind::ParenthesizedExpression => {
                if self.flag(SCAN_UNUSED_ASSIGNMENTS) {
                    self.push_unused(expr);
                }
                expr.visit_with(self);
                if self.flag(SCAN_PURE) {
                    self.declarations.unused_calls(ast, expr);
                }
            }
            _ => {
                expr.visit_with(self);
                if self.flag(SCAN_PURE) {
                    self.declarations.unused_calls(ast, expr);
                }
            }
        }
    }

    fn visit_sequence_expression(&mut self, sequence: SequenceExpression) {
        if self.flag(SCAN_UNUSED_ASSIGNMENTS) {
            let mut items = sequence.expressions(self.ast).iter();
            items.next_back();
            while let Some(id) = items.next_back() {
                self.push_unused(self.ast.get_node_in_sub_range(id));
            }
        }
        sequence.visit_children_with(self);
    }

    #[inline(never)]
    fn visit_variable_declaration(&mut self, declaration: VariableDeclaration) {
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
            let simple_binding = match ast.binding_pattern_data(pattern) {
                BindingPatternData::BindingIdentifier(binding) => {
                    let binding_id = binding.node_id();
                    self.order.leaf(binding_id);
                    Some(binding_id)
                }
                _ => {
                    pattern.visit_with(self);
                    None
                }
            };
            if let Some(init) = init {
                init.visit_with(self);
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

    fn visit_for_statement(&mut self, statement: ForStatement) {
        let node = statement.node_id();
        let start = self.order.tick();
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        statement.visit_children_with(self);
        self.top_level_state = saved;
        let extent = self.order.finish(node, start);
        if self.flag(SCAN_REDUCE_FUNCS) {
            self.declarations.loops.push(extent);
        }
        if self.flag(SCAN_BRANCHES) {
            self.declarations.branches.push(node);
        }
        if let Some(init) = statement.init(self.ast)
            && let ForStatementInitData::VariableDeclaration(declaration) =
                self.ast.for_statement_init_data(init)
        {
            self.declarations.loop_heads.insert(declaration.node_id());
        }
    }

    fn visit_for_in_statement(&mut self, statement: ForInStatement) {
        let start = self.order.tick();
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        statement.visit_children_with(self);
        self.top_level_state = saved;
        let extent = self.order.finish(statement.node_id(), start);
        if self.flag(SCAN_REDUCE_FUNCS) {
            self.declarations.loops.push(extent);
        }
        self.declarations.loop_head(
            self.ast,
            statement.left(self.ast),
            self.flag(SCAN_TRACK_GLOBALS),
        );
    }

    fn visit_for_of_statement(&mut self, statement: ForOfStatement) {
        let start = self.order.tick();
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        statement.visit_children_with(self);
        self.top_level_state = saved;
        let extent = self.order.finish(statement.node_id(), start);
        if self.flag(SCAN_REDUCE_FUNCS) {
            self.declarations.loops.push(extent);
        }
        self.declarations.loop_head(
            self.ast,
            statement.left(self.ast),
            self.flag(SCAN_TRACK_GLOBALS),
        );
    }

    fn visit_while_statement(&mut self, statement: WhileStatement) {
        let start = if self.flag(SCAN_REDUCE_FUNCS) {
            self.order.tick()
        } else {
            0
        };
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        statement.visit_children_with(self);
        self.top_level_state = saved;
        if self.flag(SCAN_REDUCE_FUNCS) {
            self.declarations.loops.push(Extent {
                start,
                end: self.order.end(),
            });
        }
        if self.flag(SCAN_BRANCHES) {
            self.declarations.branches.push(statement.node_id());
        }
    }

    fn visit_do_while_statement(&mut self, statement: DoWhileStatement) {
        let start = if self.flag(SCAN_REDUCE_FUNCS) {
            self.order.tick()
        } else {
            0
        };
        let saved = self.top_level_state;
        self.top_level_state = TopLevelState::None;
        statement.visit_children_with(self);
        self.top_level_state = saved;
        if self.flag(SCAN_REDUCE_FUNCS) {
            self.declarations.loops.push(Extent {
                start,
                end: self.order.end(),
            });
        }
    }

    fn visit_if_statement(&mut self, statement: IfStatement) {
        let ast = self.ast;
        let node = statement.node_id();
        let saved = self.top_level_state;
        if saved == TopLevelState::TopLevel {
            self.declarations.top_level_ifs.insert(node);
        }
        statement.test(ast).visit_with(self);
        let branch_state = if saved == TopLevelState::None {
            TopLevelState::None
        } else {
            TopLevelState::Joinable
        };
        self.top_level_state = branch_state;
        statement.consequent(ast).visit_with(self);
        if let Some(alternate) = statement.alternate(ast) {
            alternate.visit_with(self);
        }
        self.top_level_state = saved;
        if self.flag(SCAN_BRANCHES) {
            self.declarations.branches.push(node);
        }
    }

    fn visit_conditional_expression(&mut self, expr: ConditionalExpression) {
        expr.visit_children_with(self);
        if self.flag(SCAN_CONDITIONALS) {
            self.declarations.branches.push(expr.node_id());
        }
    }

    fn visit_logical_expression(&mut self, expr: LogicalExpression) {
        expr.visit_children_with(self);
        if self.flag(SCAN_BRANCHES) {
            self.declarations.branches.push(expr.node_id());
        }
    }

    fn visit_assignment_expression(&mut self, assignment: AssignmentExpression) {
        self.visit_assignment_inner(assignment, false);
    }

    fn visit_call_expression(&mut self, call: CallExpression) {
        let ast = self.ast;
        let callee = call.callee(ast);
        let callee_id = callee.node_id();
        if ast.node_kind(callee_id) == NodeKind::IdentifierReference {
            self.order.leaf(callee_id);
            call.arguments(ast).visit_with(self);
            let node = call.node_id();
            if self.flag(SCAN_NOINLINE) && noinline(ast, ast.span(node)) {
                self.declarations.noinline.insert(callee_id);
            }
            if self.flag(SCAN_TRACK_GLOBALS) {
                self.declarations.safe_global_reads.insert(callee_id);
            }
            if self.flag(SCAN_REDUCE_FUNCS) {
                if !call.optional(ast) {
                    self.declarations.callees.insert(callee_id);
                }
                self.declarations.callee_calls.push((callee_id, node));
            }
        } else {
            callee.visit_with(self);
            call.arguments(ast).visit_with(self);
            self.finish_non_ident_call(call, callee);
        }
    }

    fn visit_member_expression(&mut self, member: MemberExpression) {
        let ast = self.ast;
        self.visit_safe_global_expr(member.object(ast));
        let property = member.property(ast);
        if ast.node_kind(property.node_id()) != NodeKind::IdentifierName {
            property.visit_with(self);
        }
    }

    fn visit_new_expression(&mut self, new: NewExpression) {
        let ast = self.ast;
        self.visit_safe_global_expr(new.callee(ast));
        new.arguments(ast).visit_with(self);
    }

    fn visit_binary_expression(&mut self, binary: BinaryExpression) {
        let ast = self.ast;
        self.visit_safe_global_expr(binary.left(ast));
        self.visit_safe_global_expr(binary.right(ast));
    }

    fn visit_return_statement(&mut self, statement: ReturnStatement) {
        if let Some(argument) = statement.argument(self.ast) {
            argument.visit_with(self);
            if self.flag(SCAN_INLINE) {
                maybe_collect_callable(
                    self.ast,
                    argument,
                    &mut self.declarations.inline_candidates,
                );
            }
        }
    }

    fn visit_unary_expression(&mut self, unary: UnaryExpression) {
        let ast = self.ast;
        let argument = unary.argument(ast);
        argument.visit_with(self);
        match unary.operator(ast) {
            UnaryOperator::Delete => {
                let argument = unwrap_parens(ast, argument);
                if self.flag(SCAN_REDUCE_FUNCS) {
                    self.declarations.deleted.insert(argument.node_id());
                }
                if self.flag(SCAN_TRACK_GLOBALS)
                    && let ExprData::MemberExpression(member) = ast.expr_data(argument)
                {
                    self.declarations.unmark_member_global(ast, member);
                }
            }
            UnaryOperator::Typeof if self.flag(SCAN_TRACK_GLOBALS) => {
                self.declarations.mark_safe_global(ast, argument);
            }
            _ => {}
        }
    }

    fn visit_update_expression(&mut self, update: UpdateExpression) {
        update.visit_children_with(self);
        if self.flag(SCAN_TRACK_GLOBALS)
            && let SimpleAssignmentTargetData::MemberExpression(member) = self
                .ast
                .simple_assignment_target_data(update.argument(self.ast))
        {
            self.declarations.unmark_member_global(self.ast, member);
        }
    }

    fn visit_array_pattern(&mut self, array: ArrayPattern) {
        array.visit_children_with(self);
        if self.flag(SCAN_TRACK_GLOBALS) {
            let ast = self.ast;
            for id in array.elements(ast).iter() {
                if let Some(element) = ast.get_node_in_sub_range(id) {
                    self.declarations
                        .unmark_binding_pattern_member_global(ast, element);
                }
            }
        }
    }

    fn visit_assignment_pattern(&mut self, pattern: AssignmentPattern) {
        pattern.visit_children_with(self);
        if self.flag(SCAN_TRACK_GLOBALS) {
            let ast = self.ast;
            self.declarations
                .unmark_binding_pattern_member_global(ast, pattern.left(ast));
            self.declarations
                .unmark_expr_member_global(ast, pattern.right(ast));
        }
    }

    fn visit_binding_rest_element(&mut self, rest: BindingRestElement) {
        rest.visit_children_with(self);
        if self.flag(SCAN_TRACK_GLOBALS) {
            self.declarations
                .unmark_binding_pattern_member_global(self.ast, rest.argument(self.ast));
        }
    }

    fn visit_binding_property(&mut self, property: BindingProperty) {
        property.visit_children_with(self);
        if self.flag(SCAN_TRACK_GLOBALS) {
            let ast = self.ast;
            if let PropertyKeyData::Expr(expr) = ast.property_key_data(property.key(ast)) {
                self.declarations.unmark_expr_member_global(ast, expr);
            }
            self.declarations
                .unmark_binding_pattern_member_global(ast, property.value(ast));
        }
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
        let want_noinline = options.reduce_funcs || options.collapse_vars;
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
        if track_globals {
            declarations.safe_global_reads = IdSet::with_capacity(node_count);
        }
        if node_count >= 512 {
            if options.reduce_funcs {
                declarations.callees = IdSet::with_capacity(node_count);
            }
            declarations.top_level = IdSet::with_capacity(node_count);
            declarations.top_level_ifs = IdSet::with_capacity(node_count);
            declarations.joinable = IdSet::with_capacity(node_count);
        }
        let collect_writes = options.unused && !options.keep_fn_names && !options.keep_class_names;
        let collect_property_writes = options.unused && options.pristine_globals;
        let mut flags = 0u16;
        if options.dead_code {
            flags |= SCAN_STATEMENT_LISTS | SCAN_BRANCHES | SCAN_CONDITIONALS;
        } else if options.conditionals && options.target >= 2020 {
            flags |= SCAN_CONDITIONALS;
        }
        if options.reduce_funcs {
            flags |= SCAN_REDUCE_FUNCS;
        }
        if options.inline {
            flags |= SCAN_INLINE;
        }
        if collect_writes {
            flags |= SCAN_WRITES | SCAN_UNUSED_ASSIGNMENTS;
        }
        if collect_property_writes {
            flags |= SCAN_PROPERTY_WRITES | SCAN_UNUSED_ASSIGNMENTS;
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
        let mut scan = Scan {
            ast,
            semantic,
            order: TreeOrder::with_capacity(node_count),
            flags,
            top_level_state: TopLevelState::None,
            unused_assignments: Vec::new(),
            declarations,
        };
        ast.root_program().visit_with(&mut scan);
        debug_assert!(scan.unused_assignments.is_empty());
        let declarations = scan.declarations;
        debug_assert!(declarations.private_names.is_sorted());
        (declarations, scan.order)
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
                let (binding, function) = &mut self.function_list[idx];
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
    fn record_function(&mut self, symbol: Option<SymbolId>, binding: NodeId, function: Function) {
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
            self.function_list.push((binding, Some(function)));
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
            let (recorded, function) = self.function_list[(raw & DECL_INDEX_MASK) as usize];
            return (recorded == binding).then_some(function).flatten();
        }
        if raw == DECL_OVERFLOW {
            return self.overflow_functions.get(&binding).copied().flatten();
        }
        None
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

    fn iter_functions(&self) -> impl Iterator<Item = (NodeId, Function)> + '_ {
        self.function_list
            .iter()
            .filter_map(|&(name, function)| function.map(|function| (name, function)))
            .chain(
                self.overflow_functions
                    .iter()
                    .filter_map(|(&name, &function)| function.map(|function| (name, function))),
            )
    }

    #[inline]
    fn mark_safe_global(&mut self, ast: &Ast<'_>, expr: Expr) {
        let id = expr.node_id();
        match ast.node_kind(id) {
            NodeKind::IdentifierReference => {
                self.safe_global_reads.insert(id);
            }
            NodeKind::ParenthesizedExpression => {
                let id = skip_parentheses(ast, expr).node_id();
                if ast.node_kind(id) == NodeKind::IdentifierReference {
                    self.safe_global_reads.insert(id);
                }
            }
            _ => {}
        }
    }

    #[inline]
    fn unmark_member_global(&mut self, ast: &Ast<'_>, member: MemberExpression) {
        let object = member.object(ast);
        let id = object.node_id();
        match ast.node_kind(id) {
            NodeKind::IdentifierReference => {
                self.safe_global_reads.remove(id);
            }
            NodeKind::ParenthesizedExpression => {
                let id = skip_parentheses(ast, object).node_id();
                if ast.node_kind(id) == NodeKind::IdentifierReference {
                    self.safe_global_reads.remove(id);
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

    fn loop_head(&mut self, ast: &Ast<'_>, left: ForStatementLeft, track_globals: bool) {
        match ast.for_statement_left_data(left) {
            ForStatementLeftData::VariableDeclaration(declaration) => {
                self.loop_heads.insert(declaration.node_id());
            }
            ForStatementLeftData::AssignmentTarget(target) if track_globals => {
                if let AssignmentTargetData::SimpleAssignmentTarget(target) =
                    ast.assignment_target_data(target)
                    && let SimpleAssignmentTargetData::MemberExpression(member) =
                        ast.simple_assignment_target_data(target)
                {
                    self.unmark_member_global(ast, member);
                }
            }
            _ => {}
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
}

impl Reduction {
    /// Whether a `let` or `const` named `name` can keep a function in a
    /// nested block from binding its name in the enclosing function; see
    /// `Declarations::blocks_function`.
    pub(super) fn blocks_function(&self, ast: &Ast<'_>, name: AstWtf8) -> bool {
        !self.block_functions.is_empty()
            && self.block_functions.contains(ast.get_wtf8(name).as_bytes())
    }

    pub(super) fn build(
        ast: &mut Ast<'_>,
        context: &Context<'_, '_>,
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
            let mut undefined_reads = Vec::new();
            reduction.parameters = parameters::trailing_parameters(
                ast,
                None,
                &FxHashMap::default(),
                context,
                &|symbol| !context.semantic.uses(symbol).is_empty(),
                &|_| false,
                &mut undefined_reads,
                &mut reduction.trimmed_args,
                &mut dropped_args,
            );
            for node in undefined_reads {
                reduction.inlined.insert(node, Constant::Undefined);
            }
            return reduction;
        }
        if options.inline {
            let semantic = context.semantic;
            let has_comments = !ast.comments().is_empty();
            for (name, function) in declarations.iter_functions() {
                if function.generator(ast)
                    || function.r#async(ast)
                    || function.params(ast).rest(ast).is_some()
                {
                    continue;
                }
                let Some(symbol) = semantic.symbol_of(name) else {
                    continue;
                };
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
                    || semantic.scope(declaration.scope).kind != ScopeKind::Function
                {
                    continue;
                }
                if semantic
                    .uses(symbol)
                    .iter()
                    .any(|id| !semantic.reference(*id).flags.is_read_only())
                {
                    continue;
                }
                let scope_dynamic = semantic
                    .scope_of(function.node_id())
                    .is_some_and(|scope| context.dynamic.is_visible(scope));
                let has_noinline = has_comments && noinline(ast, ast.span(function.node_id()));
                if let Some((params, value)) = iife::function_value(ast, function) {
                    reduction
                        .inlinable_functions
                        .insert(symbol, (params, value));
                    if !scope_dynamic
                        && !has_noinline
                        && let Some(kind) = classify_wrapper_expr(ast, context, params, value)
                    {
                        reduction.wrapper_candidates.push(WrapperCandidate {
                            symbol,
                            binding: name,
                            function,
                            kind,
                        });
                    }
                } else if !scope_dynamic
                    && !has_noinline
                    && is_empty_void_body(ast, function.body(ast))
                    && simple_params(ast, semantic, context.dynamic, function.params(ast))
                {
                    reduction.wrapper_candidates.push(WrapperCandidate {
                        symbol,
                        binding: name,
                        function,
                        kind: WrapperKind::Empty,
                    });
                }
            }
        }
        for entry in context.semantic.iter_symbols() {
            let flags = entry.symbol.flags;
            // Strict code has no such binding in the enclosing function.
            let in_block = || {
                context.semantic.declarations(entry.id).any(|declaration| {
                    let scope = context.semantic.scope(declaration.scope);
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
            if flags.contains(SymbolFlags::FUNCTION)
                && (flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION) || in_block())
            {
                let name = ast.get_wtf8(entry.symbol.name).as_bytes().to_vec();
                declarations.block_functions.insert(name);
            }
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
                if let RemovableKind::Trackable { extent, is_var } = kind {
                    reduction.trackable.push((entry.id, extent));
                    if check_write_only && is_var {
                        var_statements.insert(entry.id);
                    }
                }
            }
            if check_write_only {
                reduction.collect_write_only(context, &var_statements, &declarations.writes);
            }
            if options.pristine_globals && !declarations.property_writes.is_empty() {
                reduction.collect_property_writes(ast, context, declarations);
            }
        }
        if options.reduce_vars {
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
                dropped_parts(ast, call, &mut finder, &pure, &mut reads);
                for read in reads {
                    reduction.dropped_reads.insert(read);
                }
                for id in finder.found {
                    reduction.remove_reference(context, id, &mut ready);
                }
            }
        }
        reduction.ready = ready;
        if options.dead_code {
            reduction.pending_branches = std::mem::take(&mut declarations.branches);
        }
        reduction.reduce(ast, context, declarations);
        // Inline trivial multi-call local wrappers and drop unused pure
        // arguments before deciding single-use moves so newly unused or
        // single-use declarations are handled in the same pass.
        loop {
            let before = reduction.removed_count;
            let inlined_wrappers = options.inline
                && !reduction.wrapper_candidates.is_empty()
                && reduction.inline_wrappers(ast, context, declarations);
            let mut dropped_args = Vec::new();
            if options.iife_params && !declarations.iife_calls.is_empty() {
                let mut prelim_trimmed = FxHashMap::default();
                let mut prelim_undefined = Vec::new();
                parameters::trailing_parameters(
                    ast,
                    Some(&declarations.iife_calls),
                    &FxHashMap::default(),
                    context,
                    &|symbol| reduction.is_used(context.semantic, symbol),
                    &|expr| reduction.expr_is_pure(ast, context, expr),
                    &mut prelim_undefined,
                    &mut prelim_trimmed,
                    &mut dropped_args,
                );
            }
            if options.side_effects {
                let mut prelim_trimmed = FxHashMap::default();
                reduction.trim_call_arguments(
                    ast,
                    context,
                    declarations,
                    &mut prelim_trimmed,
                    &mut dropped_args,
                );
            }
            if !dropped_args.is_empty() {
                reduction.remove_dropped_arg_references(ast, context, &dropped_args);
            }
            if !inlined_wrappers && reduction.removed_count == before {
                break;
            }
            reduction.reduce(ast, context, declarations);
        }
        if options.reduce_funcs {
            reduction.decide_moves(ast, context);
        }
        // A parameter that receives no argument reads `undefined`, which can
        // make a test constant, and dropping pure arguments can remove
        // references. The moves that the parameters depend on stay, so the
        // reductions continue from the moves decided so far.
        loop {
            let inlined = reduction.inlined.len();
            let removed_before = reduction.removed_count;
            let mut trimmed_args = FxHashMap::default();
            let mut dropped_args = Vec::new();
            reduction.parameters = reduction.trailing_parameters(
                ast,
                context,
                declarations,
                &mut trimmed_args,
                &mut dropped_args,
            );
            if options.side_effects {
                reduction.trim_call_arguments(
                    ast,
                    context,
                    declarations,
                    &mut trimmed_args,
                    &mut dropped_args,
                );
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
            if !options.reduce_funcs
                || (reduction.removed_count == removed && !new_removed)
                || !reduction.decide_moves(ast, context)
            {
                if new_removed {
                    // Recompute final parameter/argument trimming with updated
                    // live uses if `reduce()` removed more code.
                    let mut trimmed_args = FxHashMap::default();
                    let mut dropped_args = Vec::new();
                    reduction.parameters = reduction.trailing_parameters(
                        ast,
                        context,
                        declarations,
                        &mut trimmed_args,
                        &mut dropped_args,
                    );
                    if options.side_effects {
                        reduction.trim_call_arguments(
                            ast,
                            context,
                            declarations,
                            &mut trimmed_args,
                            &mut dropped_args,
                        );
                    }
                    reduction.trimmed_args = trimmed_args;
                }
                break;
            }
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
        if options.collapse_vars {
            reduction.collect_collapse_reads(ast, context, declarations);
        }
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
                self.remove_unreachable(ast, context, &declarations.statement_lists, &mut ready);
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
    fn decide_moves(&mut self, ast: &Ast<'_>, context: &Context<'_, '_>) -> bool {
        let mut moved = std::mem::take(&mut self.moved);
        let mut references = std::mem::take(&mut self.references);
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
                        .inlined
                        .contains_key(&context.semantic.reference(id).node)
            },
            &mut references,
        );
        self.moved = moved;
        self.references = references;
        applied
    }

    /// Decides the parameters that each function keeps, adds the reads of
    /// removed parameters that hold `undefined` to `inlined`, and records
    /// removed middle IIFE arguments in `trimmed_args` and `dropped_args`.
    fn trailing_parameters(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        trimmed_args: &mut FxHashMap<NodeId, parameters::TrimmedArgs>,
        dropped_args: &mut Vec<Expr>,
    ) -> FxHashMap<NodeId, parameters::Kept> {
        // A function that moves to a call is called immediately.
        let mut calls = declarations.iife_calls.clone();
        calls.extend(
            declarations
                .callee_calls
                .iter()
                .filter(|(callee, _)| self.moved.uses.contains_key(callee))
                .map(|&(_, call)| call),
        );
        let mut undefined_reads = Vec::new();
        let kept = {
            let is_used = |symbol| self.is_used(context.semantic, symbol);
            let is_pure_expr = |expr| self.expr_is_pure(ast, context, expr);
            parameters::trailing_parameters(
                ast,
                Some(&calls),
                &self.moved.uses,
                context,
                &is_used,
                &is_pure_expr,
                &mut undefined_reads,
                trimmed_args,
                dropped_args,
            )
        };
        for node in undefined_reads {
            self.inlined.insert(node, Constant::Undefined);
        }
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
        let callee_to_call: FxHashMap<NodeId, NodeId> =
            declarations.callee_calls.iter().copied().collect();
        let candidates = std::mem::take(&mut self.wrapper_candidates);
        let mut remaining = Vec::new();
        let mut any_changed = false;
        let mut current = candidates;
        loop {
            let mut round_changed = false;
            remaining.clear();
            for candidate in current {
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
                        if !self.may_become_constant_init(ast, context, expr) {
                            continue;
                        }
                        let Some(value) = self.constant(ast, context, expr) else {
                            remaining.push(candidate);
                            continue;
                        };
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
                };
                let uses: Vec<ReferenceId> = self.live_uses(semantic, candidate.symbol).collect();
                if uses.len() < 2 {
                    remaining.push(candidate);
                    continue;
                }
                let mut calls = Vec::with_capacity(uses.len());
                let mut missing_param_calls = 0usize;
                let mut all_ok = true;
                for &use_id in &uses {
                    let reference = semantic.reference(use_id);
                    let use_node = reference.node;
                    if reference.resolution() != NameResolution::Resolved(candidate.symbol)
                        || !declarations.callees.contains(use_node)
                        || declarations.noinline.contains(use_node)
                    {
                        all_ok = false;
                        break;
                    }
                    let Some(&call_node) = callee_to_call.get(&use_node) else {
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
                            let returned_const = self.constant(ast, context, returned).is_some();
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
                                        dropped_parts(ast, arg, &mut finder, &pure, &mut reads);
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
                                        dropped_parts(ast, arg, &mut finder, &pure, &mut reads);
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
    fn trim_call_arguments(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        trimmed_args: &mut FxHashMap<NodeId, parameters::TrimmedArgs>,
        dropped_args: &mut Vec<Expr>,
    ) {
        let semantic = context.semantic;
        let is_used = |symbol| self.is_used(semantic, symbol);
        let mut max_needed = FxHashMap::default();
        for (name, function) in declarations.iter_functions() {
            let Some(symbol) = semantic.symbol_of(name) else {
                continue;
            };
            if self.removed_symbols.contains(symbol) {
                continue;
            }
            let flags = semantic.symbol(symbol).flags;
            if !flags.contains(SymbolFlags::FUNCTION)
                || flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
                || !context.in_function.contains(symbol)
                || context.dynamic.contains(semantic, symbol)
                || context.own_arguments.contains(function.node_id())
                || semantic
                    .scope_of(function.node_id())
                    .is_some_and(|scope| context.dynamic.is_visible(scope))
            {
                continue;
            }
            let mut decls = semantic.declarations(symbol);
            let (Some(declaration), None) = (decls.next(), decls.next()) else {
                continue;
            };
            if declaration.node != name {
                continue;
            }
            if semantic
                .uses(symbol)
                .iter()
                .any(|id| !semantic.reference(*id).flags.is_read_only())
            {
                continue;
            }
            if let Some(needed) = parameters::max_needed_args(
                ast,
                semantic,
                context.dynamic,
                &is_used,
                function.params(ast),
            ) {
                max_needed.insert(symbol, needed);
            }
        }
        let mut trim_call = |call: CallExpression, needed: usize| {
            if call.optional(ast)
                || context.dropped_calls.contains(call.node_id())
                || self.wrapper_calls.contains_key(&call.node_id())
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
                let mask_limit = if kept_len < 64 {
                    (1u64 << kept_len) - 1
                } else {
                    u64::MAX
                };
                trimmed_args
                    .entry(call.node_id())
                    .and_modify(|existing| {
                        existing.len = existing.len.min(kept_len);
                        existing.dropped_mask &= mask_limit;
                    })
                    .or_insert(parameters::TrimmedArgs {
                        len: kept_len,
                        dropped_mask: 0,
                    });
            }
        };
        if !max_needed.is_empty() {
            for &(callee, call_node) in declarations
                .callee_calls
                .iter()
                .filter(|(callee, _)| declarations.callees.contains(*callee))
                .chain(&declarations.sequence_callee_calls)
            {
                let Some(ref_id) = semantic.reference_of(callee) else {
                    continue;
                };
                if self.is_removed(ref_id) {
                    continue;
                }
                let NameResolution::Resolved(symbol) = semantic.reference(ref_id).resolution()
                else {
                    continue;
                };
                let Some(&needed) = max_needed.get(&symbol) else {
                    continue;
                };
                if let NodeKindData::CallExpression(call) = ast.kind_data(call_node) {
                    trim_call(call, needed);
                }
            }
        }
        // Also trim trailing pure arguments on IIFE calls (including moved ones).
        for &call_node in declarations.iife_calls.iter().chain(
            declarations
                .callee_calls
                .iter()
                .filter(|(callee, _)| self.moved.uses.contains_key(callee))
                .map(|(_, call)| call),
        ) {
            let NodeKindData::CallExpression(call) = ast.kind_data(call_node) else {
                continue;
            };
            let mut callee = skip_parentheses(ast, call.callee(ast));
            if let Some(&function) = self.moved.uses.get(&callee.node_id()) {
                callee = function;
            }
            let (function_node, params) = match ast.expr_data(callee) {
                ExprData::Function(function) => {
                    if context.own_arguments.contains(function.node_id()) {
                        continue;
                    }
                    (function.node_id(), function.params(ast))
                }
                ExprData::ArrowFunctionExpression(arrow) => (arrow.node_id(), arrow.params(ast)),
                _ => continue,
            };
            if semantic
                .scope_of(function_node)
                .is_some_and(|scope| context.dynamic.is_visible(scope))
            {
                continue;
            }
            if let Some(needed) =
                parameters::max_needed_args(ast, semantic, context.dynamic, &is_used, params)
            {
                trim_call(call, needed);
            }
        }
    }

    /// Whether `expr` is side-effect-free under current analysis state.
    fn expr_is_pure(&self, ast: &Ast<'_>, context: &Context<'_, '_>, expr: Expr) -> bool {
        self.expr_is_pure_with(ast, context, expr, &self.inlined)
    }

    fn expr_is_pure_with(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        expr: Expr,
        inlined: &FxHashMap<NodeId, Constant>,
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
                            ArgumentData::Expr(arg)
                                if self.expr_is_pure_with(ast, context, arg, inlined)
                        )
                    });
                }
            }
            ExprData::ChainExpression(_) if context.dropped_calls.contains(unwrapped.node_id()) => {
                return true;
            }
            ExprData::ConditionalExpression(conditional)
                if let Some(&keep_first) = self.branches.get(&conditional.node_id()) =>
            {
                let kept = if keep_first {
                    conditional.consequent(ast)
                } else {
                    conditional.alternate(ast)
                };
                return self.expr_is_pure_with(ast, context, conditional.test(ast), inlined)
                    && self.expr_is_pure_with(ast, context, kept, inlined);
            }
            ExprData::LogicalExpression(logical)
                if let Some(&keep_first) = self.branches.get(&logical.node_id()) =>
            {
                return self.expr_is_pure_with(ast, context, logical.left(ast), inlined)
                    && (keep_first
                        || self.expr_is_pure_with(ast, context, logical.right(ast), inlined));
            }
            _ => {}
        }
        let pure = |node: NodeId| self.is_pure_read_with(ast, context, node, inlined);
        !may_have_side_effects_with(ast, unwrapped, &pure)
    }

    fn is_pure_read_with(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        node: NodeId,
        inlined: &FxHashMap<NodeId, Constant>,
    ) -> bool {
        if context.globals.contains_key(&node) || inlined.contains_key(&node) {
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
                        && super::parameters_end(
                            ast,
                            context.order,
                            semantic.scope(declaration.scope).node,
                        )
                        .is_none_or(|end| context.order.extent(node).start < end)
            })
    }

    /// Collects the bindings that `collapse_vars` can remove: a local
    /// variable declared once by a declaration statement, with an
    /// initializer that is not a primitive constant, and with one use
    /// outside removed code that is a read after the declarator, outside
    /// functions and classes. The traversal moves the initializer only into
    /// a read in the following code of the same statement list.
    fn collect_collapse_reads(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let semantic = context.semantic;
        // Only the conditionals rewrite removes a repeated read.
        let max_uses = if context.options.conditionals { 2 } else { 1 };
        for entry in semantic.iter_symbols() {
            // Most symbols have no use or more than one.
            let uses = semantic.uses(entry.id).len();
            if uses == 0
                || uses > max_uses && self.removed_count == 0
                || !entry.symbol.flags.intersects(
                    SymbolFlags::FUNCTION_SCOPED_VAR
                        | SymbolFlags::BLOCK_SCOPED_VAR
                        | SymbolFlags::CONST_VAR,
                )
                || !context.in_function.contains(entry.id)
                || self.removed_symbols.contains(entry.id)
                || self.inlined_symbols.contains(entry.id)
            {
                continue;
            }
            let mut uses = self.live_uses(semantic, entry.id);
            let (Some(read), second, None) = (uses.next(), uses.next(), uses.next()) else {
                continue;
            };
            drop(uses);
            if second.is_some() && max_uses < 2 {
                continue;
            }
            // `arguments` can also name the arguments object, and a value
            // in place of `__proto__` in `{ __proto__ }` sets the prototype.
            if matches!(
                ast.get_wtf8(entry.symbol.name).as_bytes(),
                b"arguments" | b"__proto__"
            ) {
                continue;
            }
            let mut iter = semantic.declarations(entry.id);
            let (Some(declaration), None) = (iter.next(), iter.next()) else {
                continue;
            };
            let Some(declarator) = declarations.statement(entry.id, declaration.node) else {
                continue;
            };
            let Some(init) = declarator.init else {
                continue;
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
                continue;
            }
            let kind = match declarator.kind {
                VariableKind::Var => true,
                VariableKind::Let | VariableKind::Const => {
                    !declarations.blocks_function(ast, entry.symbol.name)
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
                continue;
            }
            let movable = |read: ReferenceId| {
                let reference = semantic.reference(read);
                (reference.resolution() == NameResolution::Resolved(entry.id)
                    && reference.flags.is_read_only()
                    && context.order.extent(reference.node).start >= declarator.extent.end)
                    .then_some(reference.node)
            };
            // Constants are left to `reduce_vars`, and a local `typeof`
            // comparison may still name a binding with a primitive value.
            if !kind || Value::of(ast, init).is_some() {
                continue;
            }
            let Some(read) = movable(read) else {
                continue;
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
                continue;
            }
            match second {
                None => {
                    self.collapse_reads.insert(declaration.node, read);
                    collect_callable(ast, init, &mut self.collapse_functions);
                }
                Some(second) => {
                    let Some(second) = movable(second) else {
                        continue;
                    };
                    let order = context.order;
                    let pair = if order.extent(read).start < order.extent(second).start {
                        (read, second)
                    } else {
                        (second, read)
                    };
                    self.collapse_pairs.insert(declaration.node, pair);
                    collect_callable(ast, init, &mut self.collapse_functions);
                }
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
        self.removed_references
            .get(id.index())
            .copied()
            .unwrap_or(false)
    }

    /// Whether `symbol` has uses outside removed code.
    pub(super) fn is_used(&self, semantic: &Semantic<'_>, symbol: SymbolId) -> bool {
        self.live_uses(semantic, symbol).next().is_some()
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
            let len = trackable
                .iter()
                .map(|(symbol, _)| symbol.index() + 1)
                .max()
                .unwrap_or(0);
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
            let uses = semantic.uses(symbol);
            if uses
                .iter()
                .any(|&id| !semantic.reference(id).flags.is_read_only())
            {
                continue;
            }
            for &id in uses {
                let reference = semantic.reference(id);
                if context.order.extent(reference.node).start < initialized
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
            !declaration
                .flags
                .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
                || parameters_end(ast, context.order, semantic.scope(declaration.scope).node)
                    .is_some_and(|end| context.order.extent(node).start >= end)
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
                context.globals.contains_key(&node)
                    || self.inlined.contains_key(&node)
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
                    self.pure_local_read(ast, context, node) && !context.globals.contains_key(&node)
                };
                dropped_parts(ast, value, &mut finder, &pure, &mut reads);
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
                    dropped_parts(ast, init, &mut finder, &pure, &mut reads);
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

    /// Prepares `removed_references`, which marks the references in removed
    /// code.
    fn init_removed(&mut self, context: &Context<'_, '_>) {
        if !self.removed_references.is_empty() {
            return;
        }
        if self.references.is_empty() {
            self.references = sorted_references(context.order, context.semantic);
        }
        let count = self
            .references
            .iter()
            .map(|(_, id)| id.index() + 1)
            .max()
            .unwrap_or(0);
        self.removed_references = vec![false; count];
    }

    /// Marks the reference `id` as removed code, and queues its target
    /// when it loses its last use outside removed code and its declaration.
    fn remove_reference(
        &mut self,
        context: &Context<'_, '_>,
        id: ReferenceId,
        worklist: &mut Vec<SymbolId>,
    ) {
        self.init_removed(context);
        let semantic = context.semantic;
        if self.removed_references[id.index()] {
            return;
        }
        self.removed_references[id.index()] = true;
        self.removed_count += 1;
        let reference = semantic.reference(id);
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
                            !self.removed_references[use_id.index()] && {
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
            |node: NodeId| context.globals.contains_key(&node) || self.inlined.contains_key(&node);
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
                if self.constant(ast, context, init).is_none() {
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
        let mut candidate_symbols = IdSet::default();
        for entry in semantic.iter_symbols() {
            // `arguments` can also name the arguments object, and a value
            // in place of `__proto__` in `{ __proto__ }` sets the prototype.
            if !context.in_function.contains(entry.id)
                || semantic.uses(entry.id).is_empty()
                || matches!(
                    ast.get_wtf8(entry.symbol.name).as_bytes(),
                    b"arguments" | b"__proto__"
                )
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
            let Some(init) = declarator.init else {
                continue;
            };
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
                            && !declarations.blocks_function(ast, entry.symbol.name),
                        None,
                    )
                }
                _ => (false, None),
            };
            if dominates && self.may_become_constant_init(ast, context, init) {
                candidate_symbols.insert(entry.id);
                self.inline_candidates.push(InlineCandidate {
                    holder: var_holder,
                    declarator: declarator.node,
                    extent: declarator.extent,
                    symbol: entry.id,
                    binding: declaration.node,
                    scope: declaration.scope,
                    init,
                });
            }
        }
        // An initializer can read a binding inlined before it.
        self.inline_candidates
            .sort_unstable_by_key(|candidate| candidate.extent.start);
        if context.options.evaluate && !self.inline_candidates.is_empty() {
            for (index, &kind) in ast.node_kinds().raw.iter().enumerate() {
                if kind != NodeKind::BinaryExpression {
                    continue;
                }
                let NodeKindData::BinaryExpression(binary) =
                    ast.kind_data(NodeId::from_usize(index))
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
                let (left, right) = (
                    skip_parentheses(ast, binary.left(ast)),
                    skip_parentheses(ast, binary.right(ast)),
                );
                for (read, other) in [(left, right), (right, left)] {
                    let read_id = read.node_id();
                    if ast.node_kind(read_id) == NodeKind::IdentifierReference
                        && let Some(ref_id) = semantic.reference_of(read_id)
                        && let NameResolution::Resolved(symbol) =
                            semantic.reference(ref_id).resolution()
                        && candidate_symbols.contains(symbol)
                        && self.constant(ast, context, other).is_some()
                    {
                        self.compared_reads.insert(read_id, (operator, other));
                    }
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
        candidates.retain(|&candidate| {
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
                return false;
            }
            if holder.is_some_and(|holder| !declarations.top_level.contains(holder)) {
                return true;
            }
            // Cheap checks first: most initializers are not constant.
            let value = match self.eval::<true>(ast, context, init) {
                Eval::Constant(value) => value,
                Eval::Pending => return true,
                Eval::Never => return false,
            };
            let Some(cost) = cost(value, context.options.booleans) else {
                return false;
            };
            uses.clear();
            uses.extend(self.live_uses(semantic, symbol));
            if uses.is_empty() {
                return false;
            }
            let name = (context.name_length)(ast, binding);
            // The declarator `a=value,` is removed.
            let limit = uses.len() * name + name + cost + 2;
            if uses.len().saturating_mul(cost) > limit {
                if self.compared_reads.is_empty() {
                    return true;
                }
                // A comparison with a constant that folds costs nothing.
                let printed = uses
                    .iter()
                    .filter(|id| {
                        !self
                            .compared_reads
                            .get(&semantic.reference(**id).node)
                            .is_some_and(|&(operator, other)| {
                                self.constant(ast, context, other).is_some_and(|other| {
                                    Value::binary(ast, operator, value, other).is_some()
                                })
                            })
                    })
                    .count();
                if printed * cost > limit {
                    return true;
                }
            }
            if !reads_follow(ast, context, &self.moved, &uses, symbol, scope, extent) {
                return true;
            }
            let constant = match value {
                Value::Undefined => Constant::Undefined,
                Value::Null => Constant::Null,
                Value::Boolean(value) => Constant::Boolean(value),
                Value::Number(value) => Constant::Number(value),
                Value::String(value) => Constant::String(ast.add_wtf8(value)),
                Value::BigInt => return false,
            };
            self.removed.insert(binding);
            self.constant_bindings.insert(binding);
            self.inlined_symbols.insert(symbol);
            changed = true;
            for &id in &uses {
                self.inlined.insert(semantic.reference(id).node, constant);
            }
            // The reads and writes in the removed declarator are removed.
            let mut ready = std::mem::take(&mut self.ready);
            self.remove_references(ast, context, Container::Declarator(declarator), &mut ready);
            self.ready = ready;
            false
        });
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
        self.decided_with = self.inlined.len() + 1;
        let mut pending = std::mem::take(&mut self.pending_branches);
        let mut decided = Vec::new();
        // The logical expressions left undecided in this round, split into
        // those that may still become constant and those that never will.
        // Branches are listed after their children, so an operand comes before
        // the expression that holds it.
        let mut undecided_pending = IdSet::default();
        let mut undecided_never = IdSet::default();
        pending.retain(|&node| {
            match self.branch(
                ast,
                context,
                node,
                fresh,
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
    fn branch(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        node: NodeId,
        fresh: bool,
        undecided_pending: &IdSet<NodeId>,
        undecided_never: &IdSet<NodeId>,
    ) -> BranchDecision {
        // A test that can never become constant is not inspected again.
        let test = |expr: Expr| {
            if fresh {
                match self.eval::<false>(ast, context, expr) {
                    Eval::Constant(value) => value.to_boolean().ok_or(BranchDecision::Never),
                    Eval::Pending => Err(BranchDecision::Pending),
                    Eval::Never => Err(BranchDecision::Never),
                }
            } else {
                self.constant(ast, context, expr)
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
                let keep_left = if fresh {
                    match self.eval::<false>(ast, context, left) {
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
                        .constant(ast, context, left)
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
        lists: &[SubRange<Stmt>],
        ready: &mut Vec<SymbolId>,
    ) {
        // The AST and the semantic model stay fixed during reduction. Only a
        // newly decided branch can change which statements always jump.
        if self.unreachable_branches.replace(self.branches.len()) == Some(self.branches.len()) {
            return;
        }
        let semantic = context.semantic;
        // Each unreachable statement, with the references in it.
        let mut candidates = Vec::new();
        for &list in lists {
            let statements: Vec<Stmt> = list
                .iter()
                .map(|id| ast.get_node_in_sub_range(id))
                .collect();
            let Some(jump) = statements
                .iter()
                .position(|&statement| always_jumps(ast, &self.branches, statement))
            else {
                continue;
            };
            for &statement in &statements[jump + 1..] {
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
                !declares_used_outside(ast, context, statement, &removed)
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
        if references.is_empty() {
            return;
        }
        self.init_removed(context);
        for id in references {
            self.remove_reference(context, id, ready);
        }
    }

    /// The value of a call that `inline` can replace with the value that its
    /// function returns, when the arguments are constants. The traversal
    /// replaces the call, or removes it with its binding, so the value is
    /// known before the traversal; see `iife`.
    fn call_constant<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        call: CallExpression,
        outer: Option<&FxHashMap<SymbolId, Value<'a>>>,
        depth: u8,
    ) -> Option<Value<'a>> {
        const MAX_CALL_CONSTANT_DEPTH: u8 = 4;
        if call.optional(ast) || depth >= MAX_CALL_CONSTANT_DEPTH {
            return None;
        }
        let callee = skip_parentheses(ast, call.callee(ast));
        let (params, value) = match ast.expr_data(callee) {
            // A local function, which `reduce_funcs` can move to the call.
            // Bounded by `MAX_CALL_CONSTANT_DEPTH` so recursive functions terminate.
            ExprData::IdentifierReference(_) => {
                if self.inlinable_functions.is_empty() && !self.moved.has_candidate_functions() {
                    return None;
                }
                let semantic = context.semantic;
                let use_id = semantic.reference_of(callee.node_id())?;
                if !self.inlinable_functions.is_empty()
                    && let NameResolution::Resolved(symbol) =
                        semantic.reference(use_id).resolution()
                    && let Some(&inlinable) = self.inlinable_functions.get(&symbol)
                {
                    inlinable
                } else {
                    iife::inlinable(ast, self.moved.candidate_function(use_id)?)?
                }
            }
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => {
                iife::inlinable(ast, callee)?
            }
            _ => return None,
        };
        if !ast.comments().is_empty() && noinline(ast, ast.span(call.node_id())) {
            return None;
        }
        if params.rest(ast).is_some() {
            return None;
        }
        let items = params.items(ast);
        let arguments = call.arguments(ast);
        // A nested call also reads the parameters of the calls around it.
        let mut values = outer.cloned().unwrap_or_default();
        for index in 0..items.len().max(arguments.len()) {
            let argument = match arguments
                .get_node(ast, index)
                .map(|id| ast.argument_data(id))
            {
                Some(ArgumentData::Expr(argument)) => {
                    Some(self.constant_with(ast, context, argument, outer, depth)?)
                }
                Some(ArgumentData::SpreadElement(_)) => return None,
                None => None,
            };
            let Some(item) = items.get_node(ast, index) else {
                continue;
            };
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
            values.insert(symbol, argument.unwrap_or(Value::Undefined));
        }
        let nested = (!values.is_empty()).then_some(&values);
        self.constant_with(ast, context, value, nested, depth + 1)
    }

    /// Whether `call` could evaluate to a constant in `call_constant` once
    /// more bindings are inlined or single-use functions move.
    fn call_may_become_constant(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        call: CallExpression,
    ) -> bool {
        if call.optional(ast) {
            return false;
        }
        let callee = skip_parentheses(ast, call.callee(ast));
        match ast.expr_data(callee) {
            ExprData::IdentifierReference(_) => {
                if self.inlinable_functions.is_empty() && !self.moved.has_may_move() {
                    return false;
                }
                let semantic = context.semantic;
                let Some(use_id) = semantic.reference_of(callee.node_id()) else {
                    return false;
                };
                let NameResolution::Resolved(symbol) = semantic.reference(use_id).resolution()
                else {
                    return false;
                };
                if !self.inlinable_functions.contains_key(&symbol) && !self.moved.may_move(symbol) {
                    return false;
                }
            }
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => {
                if iife::inlinable(ast, callee).is_none() {
                    return false;
                }
            }
            _ => return false,
        }
        call.arguments(ast).iter().all(|id| {
            let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(id)) else {
                return false;
            };
            self.may_become_constant_init(ast, context, arg)
        })
    }

    /// Whether `expr` can ever evaluate to a constant in `Reduction::constant`,
    /// including calls to local inlinable functions or candidate moved functions.
    fn may_become_constant_init(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        expr: Expr,
    ) -> bool {
        let options = context.options;
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => {
                self.may_become_constant_init(ast, context, parenthesized.expression(ast))
            }
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::IdentifierReference(_) => true,
            ExprData::MemberExpression(_) => {
                !context.globals.is_empty() && context.globals.contains_key(&expr.node_id())
            }
            ExprData::UnaryExpression(unary) => {
                if unary.operator(ast) == UnaryOperator::Delete {
                    false
                } else if options.evaluate {
                    self.may_become_constant_init(ast, context, unary.argument(ast))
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
                    self.may_become_constant_init(ast, context, binary.left(ast))
                        && self.may_become_constant_init(ast, context, binary.right(ast))
                } else {
                    Value::of(ast, expr).is_some()
                }
            }
            ExprData::LogicalExpression(logical) => {
                options.dead_code && self.may_become_constant_init(ast, context, logical.left(ast))
            }
            ExprData::ConditionalExpression(conditional) => {
                options.dead_code
                    && self.may_become_constant_init(ast, context, conditional.test(ast))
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
                    && self.may_become_constant_init(ast, context, ast.get_node_in_sub_range(last))
            }
            ExprData::CallExpression(call) => {
                context.dropped_calls.contains(expr.node_id())
                    || options.inline && self.call_may_become_constant(ast, context, call)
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
                                ast.get_node_in_sub_range(id),
                            )
                        })
                }
            }
            _ => false,
        }
    }

    /// Evaluates `expr` in a single pass, reporting whether it is currently a
    /// constant, may become constant once more bindings are inlined, or can
    /// never become constant.
    fn eval<'a, const CALL_MAY_BECOME_CONSTANT: bool>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        expr: Expr,
    ) -> Eval<'a> {
        let options = context.options;
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => {
                self.eval::<CALL_MAY_BECOME_CONSTANT>(ast, context, parenthesized.expression(ast))
            }
            ExprData::StringLiteral(literal) => {
                Eval::Constant(Value::String(ast.get_wtf8(literal.value(ast))))
            }
            ExprData::NumericLiteral(literal) => Eval::Constant(Value::Number(literal.value(ast))),
            ExprData::BigIntLiteral(_) => Eval::Constant(Value::BigInt),
            ExprData::BooleanLiteral(literal) => Eval::Constant(Value::Boolean(literal.value(ast))),
            ExprData::NullLiteral(_) => Eval::Constant(Value::Null),
            ExprData::IdentifierReference(_) => {
                if !self.inlined.is_empty()
                    && let Some(constant) = self.inlined.get(&expr.node_id())
                {
                    return Eval::Constant(constant.value(ast));
                }
                if !context.globals.is_empty()
                    && let Some(constant) = context.globals.get(&expr.node_id())
                {
                    return Eval::Constant(constant.value(ast));
                }
                Eval::Pending
            }
            ExprData::MemberExpression(_) => {
                if !context.globals.is_empty()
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
                    match self.eval::<CALL_MAY_BECOME_CONSTANT>(ast, context, unary.argument(ast)) {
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
                    match self.eval::<CALL_MAY_BECOME_CONSTANT>(ast, context, binary.left(ast)) {
                        Eval::Never => Eval::Never,
                        Eval::Pending => {
                            if matches!(
                                self.eval::<CALL_MAY_BECOME_CONSTANT>(
                                    ast,
                                    context,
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
                            match self.eval::<CALL_MAY_BECOME_CONSTANT>(
                                ast,
                                context,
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
                match self.eval::<CALL_MAY_BECOME_CONSTANT>(ast, context, logical.left(ast)) {
                    Eval::Constant(left) => match keeps_left(logical.operator(ast), left) {
                        Some(true) => Eval::Constant(left),
                        Some(false) => {
                            self.eval::<CALL_MAY_BECOME_CONSTANT>(ast, context, logical.right(ast))
                        }
                        None => Eval::Never,
                    },
                    other => other,
                }
            }
            ExprData::ConditionalExpression(conditional) if options.dead_code => {
                match self.eval::<CALL_MAY_BECOME_CONSTANT>(ast, context, conditional.test(ast)) {
                    Eval::Constant(test) => match test.to_boolean() {
                        Some(true) => self.eval::<CALL_MAY_BECOME_CONSTANT>(
                            ast,
                            context,
                            conditional.consequent(ast),
                        ),
                        Some(false) => self.eval::<CALL_MAY_BECOME_CONSTANT>(
                            ast,
                            context,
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
                    if let Some(value) = self.call_constant(ast, context, call, None, 0) {
                        Eval::Constant(value)
                    } else if CALL_MAY_BECOME_CONSTANT
                        && self.call_may_become_constant(ast, context, call)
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
                    match self.eval::<CALL_MAY_BECOME_CONSTANT>(ast, context, expr) {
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
                                self.eval::<CALL_MAY_BECOME_CONSTANT>(
                                    ast,
                                    context,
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
                self.eval::<CALL_MAY_BECOME_CONSTANT>(ast, context, ast.get_node_in_sub_range(last))
            }
            _ => Eval::Never,
        }
    }

    /// The value of an initializer, as the traversal would compute it.
    fn constant<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        expr: Expr,
    ) -> Option<Value<'a>> {
        self.constant_with(ast, context, expr, None, 0)
    }

    /// The value of `expr`, where the reads of the symbols in `params` hold
    /// their values: the arguments of a call that `inline` can replace.
    fn constant_with<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        expr: Expr,
        params: Option<&FxHashMap<SymbolId, Value<'a>>>,
        depth: u8,
    ) -> Option<Value<'a>> {
        let options = context.options;
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => {
                self.constant_with(ast, context, parenthesized.expression(ast), params, depth)
            }
            ExprData::StringLiteral(literal) => {
                Some(Value::String(ast.get_wtf8(literal.value(ast))))
            }
            ExprData::NumericLiteral(literal) => Some(Value::Number(literal.value(ast))),
            ExprData::BigIntLiteral(_) => Some(Value::BigInt),
            ExprData::BooleanLiteral(literal) => Some(Value::Boolean(literal.value(ast))),
            ExprData::NullLiteral(_) => Some(Value::Null),
            ExprData::IdentifierReference(_) => {
                if let Some(params) = params
                    && let Some(id) = context.semantic.reference_of(expr.node_id())
                    && let NameResolution::Resolved(symbol) =
                        context.semantic.reference(id).resolution()
                    && let Some(&value) = params.get(&symbol)
                {
                    return Some(value);
                }
                if !self.inlined.is_empty()
                    && let Some(constant) = self.inlined.get(&expr.node_id())
                {
                    return Some(constant.value(ast));
                }
                if !context.globals.is_empty()
                    && let Some(constant) = context.globals.get(&expr.node_id())
                {
                    return Some(constant.value(ast));
                }
                None
            }
            ExprData::MemberExpression(_) => {
                if context.globals.is_empty() {
                    None
                } else {
                    context.globals.get(&expr.node_id()).map(|c| c.value(ast))
                }
            }
            ExprData::UnaryExpression(unary) => {
                let operator = unary.operator(ast);
                if operator == UnaryOperator::Delete {
                    None
                } else if options.evaluate {
                    let argument =
                        self.constant_with(ast, context, unary.argument(ast), params, depth)?;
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
                    let left = self.constant_with(ast, context, binary.left(ast), params, depth)?;
                    let right =
                        self.constant_with(ast, context, binary.right(ast), params, depth)?;
                    Value::binary(ast, operator, left, right)
                } else {
                    Value::of(ast, expr)
                }
            }
            ExprData::LogicalExpression(logical) if options.dead_code => {
                let left = self.constant_with(ast, context, logical.left(ast), params, depth)?;
                if keeps_left(logical.operator(ast), left)? {
                    Some(left)
                } else {
                    self.constant_with(ast, context, logical.right(ast), params, depth)
                }
            }
            ExprData::ConditionalExpression(conditional) if options.dead_code => {
                let test =
                    self.constant_with(ast, context, conditional.test(ast), params, depth)?;
                let kept = if test.to_boolean()? {
                    conditional.consequent(ast)
                } else {
                    conditional.alternate(ast)
                };
                self.constant_with(ast, context, kept, params, depth)
            }
            ExprData::CallExpression(_) | ExprData::ChainExpression(_)
                if context.dropped_calls.contains(expr.node_id()) =>
            {
                Some(Value::Undefined)
            }
            ExprData::CallExpression(call) if options.inline => {
                self.call_constant(ast, context, call, params, depth)
            }
            // A template that prints longer as a string is not inlined; see
            // `Compressor::compress_expr`.
            ExprData::TemplateLiteral(template) => {
                if !options.evaluate {
                    return Value::of(ast, expr);
                }
                let value = |expr| self.constant_with(ast, context, expr, params, depth);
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
                self.constant_with(ast, context, last, params, depth)
            }
            _ => None,
        }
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
    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn enter_node(&mut self, node: NodeKindData) {
        self.found |= match node {
            NodeKindData::CallExpression(call) => {
                crate::dynamic::direct_eval(self.ast, call).is_some()
            }
            _ => self
                .semantic
                .reference_of(node.node_id())
                .is_some_and(|id| {
                    self.semantic.reference(id).resolution()
                        == NameResolution::Resolved(self.symbol)
                }),
        };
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
                dropped_parts(ast, heritage, finder, pure, reads);
            }
        }
        ExprData::ParenthesizedExpression(parenthesized) => {
            dropped_parts(ast, parenthesized.expression(ast), finder, pure, reads);
        }
        ExprData::SequenceExpression(sequence) => {
            for id in sequence.expressions(ast).iter() {
                dropped_parts(ast, ast.get_node_in_sub_range(id), finder, pure, reads);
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
            for argument in arguments {
                dropped_parts(ast, argument, finder, pure, reads);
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
                        dropped_parts(ast, element, finder, pure, reads);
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
                values.push(property.value(ast));
            }
            for value in values {
                dropped_parts(ast, value, finder, pure, reads);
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
    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn enter_node(&mut self, node: NodeKindData) {
        if let Some(id) = self.semantic.reference_of(node.node_id()) {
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
        ExprData::MemberExpression(_) => {
            !context.globals.is_empty() && context.globals.contains_key(&expr.node_id())
        }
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

/// All references, by tree position.
pub(super) fn sorted_references(
    order: &TreeOrder,
    semantic: &Semantic<'_>,
) -> Vec<(u32, ReferenceId)> {
    let mut references = Vec::new();
    let mut sorted = true;
    let mut prev = 0;
    for entry in semantic.iter_references() {
        let start = order.extent(entry.reference.node).start;
        sorted &= start >= prev;
        prev = start;
        references.push((start, entry.id));
    }
    // References are listed in tree order.
    if !sorted {
        references.sort_unstable_by_key(|entry| entry.0);
    }
    references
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
        let mut position = order.extent(reference.node).start;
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
                position = order.extent(target.node).start;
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
            ScopeKind::Function | ScopeKind::Global | ScopeKind::Module
        ) {
            return None;
        }
        let function = declarations.function(symbol, declaration.node)?;
        return (scope.node != function.node_id()).then(|| RemovableKind::Trackable {
            extent: context.order.extent(function.node_id()),
            is_var: false,
        });
    }
    if flags.contains(SymbolFlags::CLASS) {
        let class = declarations.class(symbol, declaration.node)?;
        return (!declarations.blocks_function(ast, info.name)).then(|| RemovableKind::Trackable {
            extent: context.order.extent(class.body(ast).node_id()),
            is_var: false,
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
        Some(RemovableKind::Trackable {
            extent: declarator.extent,
            is_var: declarator.kind == VariableKind::Var,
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
    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn enter_node(&mut self, node: NodeKindData) {
        if let Some(id) = self.semantic.reference_of(node.node_id()) {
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
fn always_jumps(ast: &Ast<'_>, branches: &FxHashMap<NodeId, bool>, statement: Stmt) -> bool {
    match ast.stmt_data(statement) {
        StmtData::ReturnStatement(_)
        | StmtData::ThrowStatement(_)
        | StmtData::BreakStatement(_)
        | StmtData::ContinueStatement(_) => true,
        StmtData::BlockStatement(block) => block
            .body(ast)
            .iter()
            .any(|id| always_jumps(ast, branches, ast.get_node_in_sub_range(id))),
        StmtData::IfStatement(statement) => {
            let consequent = || always_jumps(ast, branches, statement.consequent(ast));
            let alternate = || {
                statement
                    .alternate(ast)
                    .is_some_and(|alternate| always_jumps(ast, branches, alternate))
            };
            // A constant test, as `if (true)` from a replaced global, runs
            // one branch, and so does a test that inlined bindings decide.
            let decided = branches
                .get(&statement.node_id())
                .copied()
                .or_else(|| Value::of(ast, statement.test(ast)).and_then(Value::to_boolean));
            match decided {
                Some(true) => consequent(),
                Some(false) => alternate(),
                None => consequent() && alternate(),
            }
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
    statement: Stmt,
    removed: &IdSet<NodeId>,
) -> bool {
    struct Bindings<'a, 'b> {
        ast: &'b Ast<'a>,
        semantic: &'b Semantic<'a>,
        dynamic: &'b DynamicScopes,
        in_function: &'b IdSet<SymbolId>,
        removed: &'b IdSet<NodeId>,
        found: bool,
    }
    impl<'a> Visit<'a> for Bindings<'a, '_> {
        fn ast(&self) -> &Ast<'a> {
            self.ast
        }

        fn enter_node(&mut self, node: NodeKindData) {
            if self.found {
                return;
            }
            let NodeKindData::BindingIdentifier(binding) = node else {
                return;
            };
            let Some(symbol) = self.semantic.symbol_of(binding.node_id()) else {
                return;
            };
            self.found = self.dynamic.contains(self.semantic, symbol)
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
        dynamic: context.dynamic,
        in_function: context.in_function,
        removed,
        found: false,
    };
    statement.visit_with(&mut finder);
    finder.found
}

/// Whether every parameter in `params` is a simple non-dynamic identifier
/// without a default initializer or rest parameter.
fn simple_params(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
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
        semantic
            .symbol_of(binding.node_id())
            .is_some_and(|symbol| !dynamic.contains(semantic, symbol))
    })
}

/// Whether `body` has no directives and is either empty or a bare `return;`.
fn is_empty_void_body(ast: &Ast<'_>, body: FunctionBody) -> bool {
    if !body.directives(ast).is_empty() {
        return false;
    }
    let statements = body.body(ast);
    if statements.is_empty() {
        return true;
    }
    statements.len() == 1
        && matches!(
            statements
                .get_node(ast, 0)
                .map(|statement| ast.stmt_data(statement)),
            Some(StmtData::ReturnStatement(ret)) if ret.argument(ast).is_none()
        )
}

/// Classifies a single-return function body as a trivial wrapper returning a
/// parameter or a compile-time constant expression.
fn classify_wrapper_expr(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    params: FormalParameters,
    value: Expr,
) -> Option<WrapperKind> {
    let semantic = context.semantic;
    if !simple_params(ast, semantic, context.dynamic, params) {
        return None;
    }
    let value = skip_parentheses(ast, value);
    if matches!(ast.expr_data(value), ExprData::IdentifierReference(_)) {
        if let Some(ref_id) = semantic.reference_of(value.node_id())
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
                        return Some(WrapperKind::Param(index));
                    }
                }
            }
        }
        return Some(WrapperKind::Expr(value));
    }
    Some(WrapperKind::Expr(value))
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
