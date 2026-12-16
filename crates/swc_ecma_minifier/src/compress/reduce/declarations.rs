//! Program declaration tables and per-symbol lookup indexes for reduction.

use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_ecma_ast::{
    AssignmentExpression, Ast, AstWtf8, BinaryExpression, BindingPattern, BindingPatternData,
    CallExpression, Class, Expr, ExprData, Function, IdentifierReference, MemberExpression, NodeId,
    NodeKind, NodeKindData, ObjectPropertyKindData, PropertyKey, PropertyKeyData, ScopeId,
    SimpleAssignmentTargetData, Stmt, SubRange, SymbolId, VariableDeclaration, VariableDeclarator,
    VariableKind,
};
use swc_next_ecma_semantic::{Declaration, Semantic, Symbol, SymbolFlags};

use crate::{
    compress::{
        calls, effects::pure_arguments, order::Extent, parameters, value::skip_parentheses,
    },
    id_set::IdSet,
};

/// Metadata for a collected statement list.
#[derive(Clone, Copy)]
pub(in crate::compress) struct StatementListInfo {
    pub(in crate::compress) list: SubRange<Stmt>,
    pub(in crate::compress) function_body: bool,
    pub(in crate::compress) async_generator: bool,
}

/// Compact tag encoding for `Declarations::symbol_decls`, indexed by `SymbolId`.
///
/// Tag values are ordered so that:
/// - `raw < DECL_TAG_FUNC_DECLARATOR` skips empty slots, classes, and plain
///   non-function declarators in one comparison.
/// - `raw >= DECL_TAG_DECLARATOR && raw < DECL_TAG_FUNCTION` matches all three
///   declarator tags.
pub(super) const DECL_EMPTY: u32 = 0;
pub(super) const DECL_OVERFLOW: u32 = u32::MAX;
pub(super) const DECL_TAG_MASK: u32 = 0b111 << 29;
pub(super) const DECL_INDEX_MASK: u32 = !DECL_TAG_MASK;
pub(super) const DECL_TAG_CLASS: u32 = 1 << 29;
pub(super) const DECL_TAG_DECLARATOR: u32 = 2 << 29;
pub(super) const DECL_TAG_FUNC_DECLARATOR: u32 = 3 << 29;
pub(super) const DECL_TAG_MAYBE_FUNC_DECLARATOR: u32 = 4 << 29;
pub(super) const DECL_TAG_FUNCTION: u32 = 5 << 29;

/// Single-symbol declaration entry that may name a movable function.
#[derive(Clone, Copy)]
pub(in crate::compress) enum FunctionLikeDecl {
    Function(NodeId, Function),
    FuncDeclarator(NodeId, Declarator),
    Declarator(NodeId, Declarator),
    Overflow,
}

/// Set of block-level sloppy function names, stored without per-name `Vec<u8>`
/// allocations for the common case of zero or few names.
#[derive(Default)]
pub(in crate::compress) struct BlockFunctions {
    small: Vec<AstWtf8>,
    large: Option<Box<FxHashSet<Box<[u8]>>>>,
}

impl BlockFunctions {
    const SMALL_LIMIT: usize = 16;

    #[inline]
    pub(super) fn is_empty(&self) -> bool {
        self.small.is_empty() && self.large.is_none()
    }

    #[inline]
    pub(super) fn contains(&self, ast: &Ast<'_>, name: AstWtf8) -> bool {
        if self.is_empty() {
            return false;
        }
        let target = ast.get_wtf8(name).as_bytes();
        if let Some(large) = self.large.as_deref() {
            return large.contains(target);
        }
        self.small
            .iter()
            .any(|&existing| existing == name || ast.get_wtf8(existing).as_bytes() == target)
    }

    #[cold]
    #[inline(never)]
    pub(super) fn insert(&mut self, ast: &Ast<'_>, name: AstWtf8) {
        let target = ast.get_wtf8(name).as_bytes();
        if let Some(large) = self.large.as_deref_mut() {
            if !large.contains(target) {
                large.insert(target.into());
            }
            return;
        }
        if self
            .small
            .iter()
            .any(|&existing| existing == name || ast.get_wtf8(existing).as_bytes() == target)
        {
            return;
        }
        if self.small.len() < Self::SMALL_LIMIT {
            self.small.push(name);
        } else {
            let mut set =
                FxHashSet::with_capacity_and_hasher(Self::SMALL_LIMIT * 2, Default::default());
            for existing in self.small.drain(..) {
                set.insert(ast.get_wtf8(existing).as_bytes().into());
            }
            set.insert(target.into());
            self.large = Some(Box::new(set));
        }
    }
}

/// The declarations of the AST that removal and inlining inspect, found in
/// one walk of the tree. Nodes that a transform detached from the tree stay
/// in the arena, but they are not found.
#[derive(Default)]
pub(in crate::compress) struct Declarations {
    // Hot scan-time fields grouped first for compact field offsets.
    /// `IdentifierReference` nodes in non-escaping positions for
    /// `collapse::Builder` (an unwritten member object, a call or `new`
    /// callee, a `typeof` operand, or a binary operand).
    pub(in crate::compress) safe_global_reads: IdSet<NodeId>,
    /// References that are the callee of a call that is not optional.
    pub(in crate::compress) callees: IdSet<NodeId>,
    /// The calls whose callee is a reference, optional or not.
    pub(super) callee_calls: Vec<CalleeCall>,
    /// `if`, `while`, and `for` statements, and conditional and logical
    /// expressions, whose tests may become constant, paired with their
    /// pre-order start positions.
    pub(in crate::compress) branches: Vec<(NodeId, u32)>,
    /// Per-symbol tagged index into `declarator_list`, `function_list`, or
    /// `class_list`, or `DECL_OVERFLOW` when a symbol has multiple declarations
    /// and falls back to the `overflow_*` maps.
    pub(super) symbol_decls: Vec<u32>,
    /// Single-symbol declarators, referenced by `symbol_decls`.
    pub(super) declarator_list: Vec<(SymbolId, NodeId, Declarator)>,
    /// Single-symbol function declarations with their parameters, referenced
    /// by `symbol_decls`. Entries spilled into `overflow_functions` become
    /// `None`.
    pub(super) function_list: Vec<(NodeId, Option<Function>, parameters::ParamList)>,
    /// `var` declarations directly in a function body or a program, or in
    /// a block or a kept branch of an `if` that runs whenever such a
    /// statement would, which run before any statement that follows them.
    /// A repeated pass sees the same declarations here. The traversal can join these blocks and branches
    /// into the enclosing list, but a block with lexical declarations stays,
    /// and a function that moves out of it must not read them; see
    /// `inline::scopes_left`.
    pub(in crate::compress) top_level: IdSet<NodeId>,
    /// `if` statements that run whenever a statement of a function body or a
    /// program would. The branch that a constant test keeps does too.
    pub(super) top_level_ifs: IdSet<NodeId>,
    /// `var` declarations that can join `top_level`: those in the `if`
    /// branches of a function body or a program, and in the blocks and `if`
    /// branches in them.
    pub(super) joinable: IdSet<NodeId>,
    /// The block that directly holds each `var` declaration outside
    /// `top_level`, by declaration. A read that follows the declaration in
    /// the block runs after it; see `Reduction::try_push_inline_candidate`.
    pub(super) var_blocks: FxHashMap<NodeId, NodeId>,
    /// Globals from `collapse::stable_global_index` written through a member
    /// property, as in `globalThis.Object = a` or `globalThis.Object.assign = a`.
    pub(in crate::compress) patched_globals: u32,
    /// Global numeric functions from `builtins::numeric_global_bit` written or
    /// deleted through a member property, as in `globalThis.isNaN = f`.
    pub(in crate::compress) patched_numeric_globals: u32,
    /// Equality `BinaryExpression`s with at least one identifier (or
    /// parenthesized identifier) operand, for `Reduction::collect_compared_reads`.
    pub(super) eq_binaries: Vec<BinaryExpression>,
    /// Plain writes to a name, as in `a = b`, with the target reference.
    pub(super) writes: Vec<(NodeId, Write)>,
    /// The scope of each function and arrow function that has parameters,
    /// with its `parameters_end` value.
    pub(in crate::compress) parameter_ends: Vec<(ScopeId, u32)>,
    /// The list that holds the parameters of `function_list` and of
    /// `iife_calls`.
    pub(super) param_symbols: Vec<u32>,
    /// Function declarations with simple parameters and an empty or
    /// single-`return` body (without directives, async, or generator),
    /// collected during `scan` for `Reduction::collect_wrapper_candidates`.
    pub(super) wrapper_functions: Vec<(NodeId, Function, parameters::ParamList, Option<Expr>)>,
    /// Nested statement lists in tree order, for return-guard analysis.
    pub(in crate::compress) statement_lists: Vec<StatementListInfo>,
    /// Statement lists (`len >= 2`) with at least one non-final statement that
    /// can always jump without any newly decided `if` branch.
    pub(super) always_jump_lists: Vec<SubRange<Stmt>>,
    /// Statement lists (`len >= 2`) with at least one non-final statement that
    /// can jump only if an `if` branch inside its extent is decided.
    pub(super) conditional_jump_lists: Vec<(SubRange<Stmt>, Extent)>,
    /// Single-symbol class declarations, referenced by `symbol_decls`.
    pub(super) class_list: Vec<(NodeId, Class)>,
    /// Fallback for redeclared symbols or bindings without a symbol.
    pub(super) overflow_declarators: FxHashMap<NodeId, Option<Declarator>>,
    pub(super) overflow_functions: FxHashMap<NodeId, Option<Function>>,
    pub(super) overflow_classes: FxHashMap<NodeId, Option<Class>>,
    /// Calls with `/* #__PURE__ */` annotations whose values expression
    /// statements leave unused. The traversal keeps only their arguments.
    pub(super) unused_calls: Vec<Expr>,
    /// Non-optional calls whose callee is a sequence ending in a reference,
    /// with that trailing reference as the callee.
    pub(super) sequence_callee_calls: Vec<CalleeCall>,
    /// References that are the callee of a call, optional or not, annotated
    /// with `/*@__NOINLINE__*/` or `/*#__NOINLINE__*/`, and the initializers
    /// of the aliases that such a callee reads.
    pub(in crate::compress) noinline: IdSet<NodeId>,
    /// Operands of `delete`.
    pub(in crate::compress) deleted: IdSet<NodeId>,
    /// Writes to a property of the global object, as in `globalThis.a = b`
    /// or `Object.assign(globalThis, { a })`, in a script with `top_level`.
    /// They write the global `var` or function of that name.
    pub(in crate::compress) global_object_writes: Vec<GlobalWrite>,
    /// Extents of loop statements.
    pub(in crate::compress) loops: Vec<Extent>,
    /// Tree positions of private names, such as `#a` in `b.#a`, sorted.
    pub(super) private_names: Vec<u32>,
    /// Names of function declarations in blocks. Outside strict code, such
    /// a function also binds its name in the enclosing function unless a
    /// `let` or `const` of the name in an enclosing block prevents it.
    pub(super) block_functions: BlockFunctions,
    /// Generator `Function` nodes found during `Declarations::scan`.
    pub(in crate::compress) generator_functions: IdSet<NodeId>,
    /// `(enclosing_fn, function_body)` pairs whose `FunctionBody` has at least
    /// one directive, found during `Declarations::scan`.
    pub(in crate::compress) directive_bodies: Vec<(NodeId, NodeId)>,
    /// Calls whose callee is a function expression.
    pub(in crate::compress) iife_calls: Vec<parameters::Iife>,
    /// Calls of function expressions or arrow functions that initialize a
    /// variable declarator.
    pub(in crate::compress) iife_inits: Vec<CallExpression>,
    /// Unused assignments to static function properties, with receiver reference.
    pub(super) property_writes: Vec<(NodeId, AssignmentExpression)>,
    /// First enclosing function node directly containing a `typeof` expression
    /// (stored inline to avoid a `Vec` allocation on single-function files).
    pub(in crate::compress) typeof_fn: Option<NodeId>,
    /// Additional enclosing function nodes directly containing a `typeof`
    /// expression.
    pub(in crate::compress) typeof_functions: Vec<NodeId>,
    /// Function-local `var` bindings whose initializers can be primitive at
    /// `enter_var_declaration_stmt`, collected during `Declarations::scan` so
    /// `typeofs` does not scan every binding of enclosing function scopes.
    pub(in crate::compress) typeof_vars: Vec<(SymbolId, NodeId)>,
    /// `FormalParameters` nodes that have decorators, default initializers,
    /// destructuring patterns, or TS parameter properties.
    pub(in crate::compress) complex_params: Vec<NodeId>,
    /// Scopes of `catch` clauses that declare a parameter binding.
    pub(in crate::compress) catch_scopes: Vec<ScopeId>,
}

const CALLEE_CALL_OPTIONAL_BIT: u32 = 1 << 31;
const CALLEE_CALL_ARGS_MASK: u32 = !CALLEE_CALL_OPTIONAL_BIT;

/// A call with the reference that it calls and the number of its arguments.
#[derive(Clone, Copy)]
pub(super) struct CalleeCall {
    pub(super) callee: NodeId,
    pub(super) call: CallExpression,
    /// Low 31 bits: argument count; top bit: whether the call is optional.
    arguments_and_flags: u32,
}

impl CalleeCall {
    #[inline]
    pub(super) fn new(
        callee: NodeId,
        call: CallExpression,
        arguments: usize,
        optional: bool,
    ) -> Self {
        let count = (arguments as u32).min(CALLEE_CALL_ARGS_MASK);
        Self {
            callee,
            call,
            arguments_and_flags: count
                | if optional {
                    CALLEE_CALL_OPTIONAL_BIT
                } else {
                    0
                },
        }
    }

    #[inline]
    pub(super) fn arguments(self) -> u32 {
        self.arguments_and_flags & CALLEE_CALL_ARGS_MASK
    }

    #[inline]
    pub(super) fn is_optional(self) -> bool {
        self.arguments_and_flags & CALLEE_CALL_OPTIONAL_BIT != 0
    }
}

/// An assignment whose right-hand side survives removal of its target.
#[derive(Clone, Copy)]
pub(super) struct Write {
    pub(super) assignment: AssignmentExpression,
    /// Whether the value of the assignment is unused: it is the expression
    /// of an expression statement or an item of a sequence whose value is
    /// unused, other than the last.
    pub(super) unused: bool,
}

/// A write to properties of the global object of a script.
#[derive(Clone, Copy)]
pub(in crate::compress) enum GlobalWrite {
    /// An assignment, as `globalThis.a` in `globalThis.a = b`.
    Member(MemberExpression),
    /// The key that `Object.defineProperty(globalThis, "a", b)`,
    /// `Reflect.defineProperty`, or `Reflect.set(globalThis, "a", b)`
    /// writes.
    Key(Expr),
    /// The source whose keys `Object.assign(globalThis, { a })` or
    /// `Object.defineProperties(globalThis, { a: b })` writes. It can also
    /// be a variable that an object literal initializes and that no other
    /// code reads, as `b` in `const b = { a }; Object.assign(globalThis, b)`.
    Keys(Expr),
    /// The global object goes where the scan does not follow it, as in
    /// `f(globalThis)` or `a.b = globalThis`. Code can then write any of
    /// its properties.
    Escape,
}

impl Declarations {
    /// Calls `f` with each property name that `write` names statically, or
    /// with `None` when the write has keys that are not known, as the keys
    /// of `b` in `Object.assign(globalThis, b())` or
    /// `Object.assign(globalThis, { ...b })`, or `b` in `globalThis[b] = c`.
    /// Such a write can write any global binding.
    pub(in crate::compress) fn global_write_names<'a>(
        &self,
        ast: &Ast<'a>,
        semantic: &Semantic<'_>,
        write: GlobalWrite,
        mut f: impl FnMut(Option<&'a str>),
    ) {
        let source = match write {
            GlobalWrite::Member(member) => {
                self.global_key_name(ast, semantic, member.property(ast), &mut f);
                return;
            }
            GlobalWrite::Key(key) => {
                self.global_key_expr_name(ast, semantic, key, &mut f);
                return;
            }
            GlobalWrite::Keys(source) => skip_parentheses(ast, source),
            GlobalWrite::Escape => {
                f(None);
                return;
            }
        };
        let object = match ast.expr_data(source) {
            ExprData::ObjectExpression(object) => Some(object),
            // A variable that no other code reads, so that no code can add
            // keys to its object, as `b.c = d` can.
            ExprData::IdentifierReference(reference) => self
                .constant_init(semantic, reference)
                .filter(|&(symbol, _)| semantic.uses(symbol).len() == 1)
                .and_then(
                    |(_, init)| match ast.expr_data(skip_parentheses(ast, init)) {
                        ExprData::ObjectExpression(object) => Some(object),
                        _ => None,
                    },
                ),
            _ => None,
        };
        let Some(object) = object else {
            f(None);
            return;
        };
        for id in object.properties(ast).iter() {
            match ast.object_property_kind_data(ast.get_node_in_sub_range(id)) {
                ObjectPropertyKindData::ObjectProperty(property) => {
                    self.global_key_name(ast, semantic, property.key(ast), &mut f);
                }
                ObjectPropertyKindData::SpreadElement(_) => f(None),
            }
        }
    }

    /// Calls `f` with the name of `key`, or with `None` when the name is
    /// not known.
    fn global_key_name<'a>(
        &self,
        ast: &Ast<'a>,
        semantic: &Semantic<'_>,
        key: PropertyKey,
        f: &mut impl FnMut(Option<&'a str>),
    ) {
        match ast.property_key_data(key) {
            PropertyKeyData::IdentifierName(name) => f(Some(ast.get_utf8(name.name(ast)))),
            PropertyKeyData::Expr(key) => self.global_key_expr_name(ast, semantic, key, f),
        }
    }

    /// Calls `f` with the name that the key expression `key` gives, or with
    /// `None` when the name is not known. A variable that only its
    /// declaration assigns gives the name of its initializer, as `b` in
    /// `const b = "a"; globalThis[b] = c`. A number or a symbol, as in
    /// `globalThis[Symbol.for("a")] = b`, names no binding.
    fn global_key_expr_name<'a>(
        &self,
        ast: &Ast<'a>,
        semantic: &Semantic<'_>,
        key: Expr,
        f: &mut impl FnMut(Option<&'a str>),
    ) {
        let mut key = skip_parentheses(ast, key);
        if let ExprData::IdentifierReference(reference) = ast.expr_data(key)
            && let Some((_, init)) = self.constant_init(semantic, reference)
        {
            key = skip_parentheses(ast, init);
        }
        match ast.expr_data(key) {
            ExprData::StringLiteral(name) => {
                if let Some(name) = ast.get_wtf8(name.value(ast)).as_str() {
                    f(Some(name));
                }
            }
            ExprData::NumericLiteral(_) | ExprData::BigIntLiteral(_) => {}
            _ if is_symbol(ast, semantic, key) => {}
            _ => f(None),
        }
    }

    /// The binding and initializer of the variable that `reference` reads
    /// when only its declaration assigns the variable.
    fn constant_init(
        &self,
        semantic: &Semantic<'_>,
        reference: IdentifierReference,
    ) -> Option<(SymbolId, Expr)> {
        let symbol = semantic
            .reference_of(reference.node_id())
            .and_then(|id| semantic.reference(id).symbol)?;
        if semantic.declarations(symbol).len() != 1
            || semantic
                .uses(symbol)
                .iter()
                .any(|&id| semantic.reference(id).flags.is_write())
        {
            return None;
        }
        let binding = semantic
            .declaration(semantic.symbol(symbol).declaration)
            .node;
        Some((symbol, self.declarator(symbol, binding)?.init?))
    }
}

/// Whether `expr` is a symbol: `Symbol(a)`, `Symbol.for(a)`, or a
/// well-known symbol, as `Symbol.iterator`.
fn is_symbol(ast: &Ast<'_>, semantic: &Semantic<'_>, expr: Expr) -> bool {
    let is_global_symbol = |expr: Expr| {
        matches!(ast.expr_data(skip_parentheses(ast, expr)),
            ExprData::IdentifierReference(reference)
                if ast.get_utf8(reference.name(ast)) == "Symbol"
                    && semantic
                        .reference_of(reference.node_id())
                        .is_some_and(|id| semantic.reference(id).symbol.is_none()))
    };
    match ast.expr_data(expr) {
        ExprData::CallExpression(call) => {
            let callee = skip_parentheses(ast, call.callee(ast));
            match ast.expr_data(callee) {
                ExprData::MemberExpression(member) => {
                    calls::property_name(ast, member) == Some("for")
                        && is_global_symbol(member.object(ast))
                }
                _ => is_global_symbol(callee),
            }
        }
        ExprData::MemberExpression(member) => is_global_symbol(member.object(ast)),
        _ => false,
    }
}

/// The declarator of a binding, with the parts that the analysis reads,
/// read once when the program tree is scanned. Declarators that are not in
/// the tree are not recorded.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::compress) struct Declarator {
    pub(in crate::compress) node: VariableDeclarator,
    /// The declaration that holds the declarator.
    pub(in crate::compress) holder: VariableDeclaration,
    pub(in crate::compress) init: Option<Expr>,
    /// The kind of the declaration.
    pub(in crate::compress) kind: VariableKind,
    /// Whether this declarator is inside a `for`/`for-in`/`for-of` loop head.
    pub(in crate::compress) in_loop_head: bool,
    pub(in crate::compress) extent: Extent,
}

/// Records `value` for `key`, or `None` when another value was recorded.
pub(super) fn record<K: std::hash::Hash + Eq, V: Copy + PartialEq>(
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
    /// Records the name of a function declaration that is in a block or is
    /// the body of an `if` outside strict code; see `block_functions`.
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(in crate::compress) fn record_block_function(
        &mut self,
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        scopes: &crate::compress::ScopeInfo,
        symbol: SymbolId,
        info: Symbol,
        first_decl: Option<Declaration>,
        has_multiple_decls: bool,
    ) {
        let flags = info.flags;
        if !flags.contains(SymbolFlags::FUNCTION) {
            return;
        }
        // Strict code has no such binding in the enclosing function.
        let in_block = || {
            first_decl.is_some_and(|d| scopes.is_non_strict_block(d.scope))
                || (has_multiple_decls
                    && semantic
                        .declarations(symbol)
                        .skip(1)
                        .any(|d| scopes.is_non_strict_block(d.scope)))
        };
        if flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION) || in_block() {
            self.block_functions.insert(ast, info.name);
        }
    }

    #[inline]
    pub(super) fn record_typeof_fn(&mut self, enclosing_fn: NodeId) {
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
    pub(super) fn grow_symbol_decls(&mut self, index: usize) {
        let new_len = (index + 1).next_power_of_two().max(8);
        self.symbol_decls.resize(new_len, DECL_EMPTY);
    }

    #[cold]
    #[inline(never)]
    pub(super) fn spill_symbol(&mut self, symbol_idx: usize) {
        let existing = self.symbol_decls[symbol_idx];
        self.symbol_decls[symbol_idx] = DECL_OVERFLOW;
        let idx = (existing & DECL_INDEX_MASK) as usize;
        match existing & DECL_TAG_MASK {
            DECL_TAG_DECLARATOR | DECL_TAG_FUNC_DECLARATOR | DECL_TAG_MAYBE_FUNC_DECLARATOR => {
                let (_, binding, decl) = self.declarator_list[idx];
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
    pub(super) fn record_declarator(
        &mut self,
        symbol: Option<SymbolId>,
        binding: NodeId,
        decl: Declarator,
        tag: u32,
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
            self.declarator_list.push((symbol, binding, decl));
            self.symbol_decls[symbol_idx] = tag | idx;
        } else {
            if slot != DECL_OVERFLOW {
                self.spill_symbol(symbol_idx);
            }
            record(&mut self.overflow_declarators, binding, decl);
        }
    }

    #[inline]
    pub(super) fn record_function(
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
    pub(super) fn record_class(&mut self, symbol: Option<SymbolId>, binding: NodeId, class: Class) {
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
    pub(super) fn is_function_var(&self, symbol: SymbolId) -> bool {
        self.symbol_decls
            .get(symbol.index())
            .is_some_and(|&slot| slot & DECL_TAG_MASK == DECL_TAG_FUNC_DECLARATOR)
    }

    /// Whether `symbol` has a single recorded function declaration or
    /// function-initialized variable declarator.
    #[inline]
    pub(super) fn is_pure_callee_candidate(&self, symbol: SymbolId) -> bool {
        self.symbol_decls.get(symbol.index()).is_some_and(|&slot| {
            matches!(
                slot & DECL_TAG_MASK,
                DECL_TAG_FUNCTION | DECL_TAG_FUNC_DECLARATOR
            )
        })
    }

    #[inline]
    pub(super) fn declarator(&self, symbol: SymbolId, binding: NodeId) -> Option<Declarator> {
        let raw = self
            .symbol_decls
            .get(symbol.index())
            .copied()
            .unwrap_or(DECL_EMPTY);
        if (DECL_TAG_DECLARATOR..DECL_TAG_FUNCTION).contains(&raw) {
            let (_, recorded, decl) = self.declarator_list[(raw & DECL_INDEX_MASK) as usize];
            return (recorded == binding).then_some(decl);
        }
        if raw == DECL_OVERFLOW {
            return self.overflow_declarators.get(&binding).copied().flatten();
        }
        None
    }

    #[inline]
    pub(in crate::compress) fn function(
        &self,
        symbol: SymbolId,
        binding: NodeId,
    ) -> Option<Function> {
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
    pub(super) fn function_index(&self, symbol: SymbolId) -> Option<usize> {
        let raw = self
            .symbol_decls
            .get(symbol.index())
            .copied()
            .unwrap_or(DECL_EMPTY);
        (raw & DECL_TAG_MASK == DECL_TAG_FUNCTION).then_some((raw & DECL_INDEX_MASK) as usize)
    }

    #[inline]
    pub(super) fn has_function(&self, symbol: SymbolId, binding: NodeId) -> bool {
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
    pub(super) fn class(&self, symbol: SymbolId, binding: NodeId) -> Option<Class> {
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
    pub(super) fn has_class(&self, symbol: SymbolId, binding: NodeId) -> bool {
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
    pub(super) fn unmark_member_global(&mut self, ast: &Ast<'_>, member: MemberExpression) {
        let prop_bytes = match ast.property_key_data(member.property(ast)) {
            PropertyKeyData::IdentifierName(ident) => {
                let name = ident.name(ast);
                let len = name.len();
                ((3..=8).contains(&len) || len == 10).then(|| ast.get_utf8(name).as_bytes())
            }
            PropertyKeyData::Expr(expr) => match ast.expr_data(expr) {
                ExprData::StringLiteral(literal) => {
                    let value = literal.value(ast);
                    let len = value.len();
                    ((3..=8).contains(&len) || len == 10).then(|| ast.get_wtf8(value).as_bytes())
                }
                _ => None,
            },
        };
        if let Some(bytes) = prop_bytes {
            if let Some(index) = crate::compress::collapse::stable_global_index(bytes) {
                self.patched_globals |= 1 << index;
            } else {
                self.patched_numeric_globals |=
                    crate::compress::builtins::numeric_global_bit(bytes);
            }
        }
        let mut object = member.object(ast);
        loop {
            match ast.expr_data(object) {
                ExprData::ParenthesizedExpression(paren) => {
                    object = paren.expression(ast);
                }
                ExprData::IdentifierReference(ident) => {
                    self.safe_global_reads.remove(ident.node_id());
                    return;
                }
                ExprData::MemberExpression(inner) => {
                    let inner_bytes = match ast.property_key_data(inner.property(ast)) {
                        PropertyKeyData::IdentifierName(ident) => {
                            let name = ident.name(ast);
                            (3..=7)
                                .contains(&name.len())
                                .then(|| ast.get_utf8(name).as_bytes())
                        }
                        PropertyKeyData::Expr(expr) => match ast.expr_data(expr) {
                            ExprData::StringLiteral(literal) => {
                                let value = literal.value(ast);
                                (3..=7)
                                    .contains(&value.len())
                                    .then(|| ast.get_wtf8(value).as_bytes())
                            }
                            _ => None,
                        },
                    };
                    if let Some(bytes) = inner_bytes
                        && let Some(index) = crate::compress::collapse::stable_global_index(bytes)
                    {
                        self.patched_globals |= 1 << index;
                    }
                    return;
                }
                _ => return,
            }
        }
    }

    #[inline]
    pub(super) fn unmark_expr_member_global(&mut self, ast: &Ast<'_>, expr: Expr) {
        let expr = skip_parentheses(ast, expr);
        if let ExprData::MemberExpression(member) = ast.expr_data(expr) {
            self.unmark_member_global(ast, member);
        }
    }

    #[inline]
    pub(super) fn unmark_binding_pattern_member_global(
        &mut self,
        ast: &Ast<'_>,
        pattern: BindingPattern,
    ) {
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
    pub(super) fn unused_calls(&mut self, ast: &Ast<'_>, expr: Expr) {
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
    pub(in crate::compress) fn has_private_name(&self, extent: Extent) -> bool {
        let first = self
            .private_names
            .partition_point(|&start| start < extent.start);
        self.private_names
            .get(first)
            .is_some_and(|&start| start < extent.end)
    }

    /// Records the `var` declarations of a statement in an `if` branch that
    /// may join the top level, and of the blocks and `if` branches in it.
    pub(super) fn joinable_statement(&mut self, ast: &Ast<'_>, statement: Stmt) {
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
    pub(super) fn top_level_statement(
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
    pub(super) fn function_init_end(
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
    pub(in crate::compress) fn joinable(&self, declaration: NodeId) -> bool {
        self.top_level.contains(declaration) || self.joinable.contains(declaration)
    }

    /// Whether a `let` or `const` named `name` can keep a function in a
    /// nested block from binding its name in the enclosing function.
    #[inline]
    pub(in crate::compress) fn blocks_function(&self, ast: &Ast<'_>, name: AstWtf8) -> bool {
        self.block_functions.contains(ast, name)
    }

    /// The declarator of a binding and the declaration statement that holds
    /// it. Declarators in loop heads are excluded.
    #[inline]
    pub(in crate::compress) fn statement(
        &self,
        symbol: SymbolId,
        binding: NodeId,
    ) -> Option<Declarator> {
        let declarator = self.declarator(symbol, binding)?;
        (!declarator.in_loop_head).then_some(declarator)
    }

    /// Length of `symbol_decls`, used to pre-size per-symbol bitsets.
    #[inline]
    pub(in crate::compress) fn symbol_decl_len(&self) -> usize {
        self.symbol_decls.len()
    }

    /// Number of recorded single-symbol function declarations.
    #[inline]
    pub(in crate::compress) fn function_count(&self) -> usize {
        self.function_list.len()
    }

    /// Invokes `f` with `(symbol, raw_entry)` for each symbol in `symbol_decls`
    /// that may declare a function or statement-level function/alias
    /// initializer, skipping empty slots, classes, and plain non-function
    /// declarators.
    #[inline]
    pub(in crate::compress) fn for_each_function_like_symbol(
        &self,
        mut f: impl FnMut(SymbolId, u32),
    ) {
        for (idx, &raw) in self.symbol_decls.iter().enumerate() {
            if raw < DECL_TAG_FUNC_DECLARATOR {
                continue;
            }
            f(SymbolId::from_usize(idx), raw);
        }
    }

    /// Decodes a raw `symbol_decls` entry yielded by
    /// `for_each_function_like_symbol`, returning `None` for detached functions
    /// and loop-head declarators.
    #[inline]
    pub(in crate::compress) fn decode_function_like_decl(
        &self,
        raw: u32,
    ) -> Option<FunctionLikeDecl> {
        let decl = match raw & DECL_TAG_MASK {
            DECL_TAG_FUNCTION => {
                let (binding, function, _) = self.function_list[(raw & DECL_INDEX_MASK) as usize];
                FunctionLikeDecl::Function(binding, function?)
            }
            DECL_TAG_FUNC_DECLARATOR => {
                let (_, binding, declarator) =
                    self.declarator_list[(raw & DECL_INDEX_MASK) as usize];
                if declarator.in_loop_head {
                    return None;
                }
                FunctionLikeDecl::FuncDeclarator(binding, declarator)
            }
            DECL_TAG_MAYBE_FUNC_DECLARATOR => {
                let (_, binding, declarator) =
                    self.declarator_list[(raw & DECL_INDEX_MASK) as usize];
                if declarator.in_loop_head {
                    return None;
                }
                FunctionLikeDecl::Declarator(binding, declarator)
            }
            _ => FunctionLikeDecl::Overflow,
        };
        Some(decl)
    }

    /// Whether `symbol` has a declaration whose initializer could ever resolve
    /// to a function or an alias of one.
    #[inline]
    pub(in crate::compress) fn may_declare_function_or_alias(&self, symbol: SymbolId) -> bool {
        self.symbol_decls
            .get(symbol.index())
            .is_some_and(|&raw| raw >= DECL_TAG_FUNC_DECLARATOR)
    }
}
