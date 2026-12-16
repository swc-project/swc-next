//! Collapses single-use local initializers and assignments into following reads
//! (`collapse_vars`).
//!
//! Moves a value forward only when intermediate code cannot observe or change
//! it, respecting side effects, comments, and `/* #__NOINLINE__ */`.
//!
//! ```js
//! // Before
//! var a = f(), b = a.c;
//! return b.d;
//!
//! // After
//! return f().c.d;
//! ```

use std::cell::RefCell;

use rustc_hash::FxHashMap;
use swc_next_allocator::Idx;
use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrowFunctionExpression, AssignmentOperator, AssignmentTargetData, Ast,
    AstUtf8, AstWtf8, AwaitExpression, BinaryOperator, BindingPatternData, Class, DeclData, Expr,
    ExprData, ForStatementInit, ForStatementInitData, ForStatementLeftData, Function,
    IdentifierReference, LogicalOperator, NodeId, NodeKind, ObjectPropertyKindData, PropertyKey,
    PropertyKeyData, ScopeId, SimpleAssignmentTargetData, Stmt, StmtData, SubRange, SymbolId,
    UnaryOperator, VariableDeclaration, VariableDeclarator, VariableKind, Visit, VisitWith,
    YieldExpression,
};
use swc_next_ecma_semantic::{Declaration, Reference, Semantic, SymbolFlags};

use super::{
    Compressor, ParameterStarts, ScopeInfo,
    annotations::has_comments,
    booleans::{
        self, AND_OPERAND, Context, Flags, KEPT_MEMBER, NAMING_POSITION, NEGATED,
        REFERENCE_POSITION, TRUTHY, TYPEOF_MEMBER, UNUSED,
    },
    effects::may_have_side_effects,
    is_initialized,
    order::TreeOrder,
    statements,
    value::{Value, skip_parentheses},
};
#[cfg(debug_assertions)]
use crate::node_flags::EXPR_LOCAL_REF;
use crate::{
    dynamic::DynamicScopes,
    id_set::IdSet,
    node_flags::{
        EXPR_COLLAPSE_ASSIGNABLE, EXPR_COLLAPSE_CAPTURED, EXPR_COLLAPSE_STABLE, EXPR_STABLE_BASE,
        NodeFlags, P_COLLAPSE_CAPTURED, P_COLLAPSE_STABLE, P_STABLE_BASE,
    },
};

/// The bindings and references that `collapse_vars` uses, decided before the
/// traversal.
#[derive(Default)]
pub(super) struct Collapse {
    /// The only read of each binding whose initializer can move into it, by
    /// binding.
    reads: FxHashMap<NodeId, NodeId>,
    /// The two reads of each binding whose initializer can move into the
    /// first read once the traversal removed the second, by binding.
    pairs: FxHashMap<NodeId, (NodeId, NodeId)>,
    /// The reads of each binding initialized with an object literal whose
    /// initializer can move into the last remaining read once the traversal
    /// removed the others, by binding.
    groups: FxHashMap<NodeId, Box<[NodeId]>>,
    /// Reads duplicated by a rewrite, whose single- or two-read collapse plans
    /// are no longer valid.
    invalidated_reads: IdSet<NodeId>,
    /// Reads that a `with` object can bind to its property, which a call
    /// of the read passes as `this`.
    dynamic: IdSet<NodeId>,
    /// Reads of the standard global objects in `STABLE_NAMESPACES`, whose
    /// static properties, such as `Object.assign`, are data that no value
    /// changes; see `CompressOptions::pristine_globals`.
    namespaces: IdSet<NodeId>,
    /// Uninitialized local `var`/`let` bindings with one live read and only
    /// plain assignments, tracked across conditional assignment hoisting so
    /// the final assignment and its declarator can drop together.
    pub(super) single_writes: RefCell<SingleWrites>,
}

/// An uninitialized local `var` or `let` binding with one live read and one or
/// more plain assignments in the same function, whose declaration and final
/// assignment can drop once conditional hoisting merges all writes into one.
#[derive(Clone, Copy)]
struct SingleReadWrite {
    declarator: NodeId,
    read: NodeId,
    writes: u32,
}

/// Tracks uninitialized single-read local bindings whose plain assignments can
/// merge in `conditionals::hoist_assignment` and drop with their declarator in
/// `collapse_vars`.
#[derive(Default)]
pub(super) struct SingleWrites {
    bindings: FxHashMap<SymbolId, SingleReadWrite>,
    refs: FxHashMap<NodeId, SymbolId>,
    reads: FxHashMap<NodeId, SymbolId>,
    declarators: IdSet<NodeId>,
}

impl SingleWrites {
    pub(super) fn insert(
        &mut self,
        symbol: SymbolId,
        declarator: NodeId,
        read: NodeId,
        writes: &[NodeId],
    ) {
        self.bindings.insert(
            symbol,
            SingleReadWrite {
                declarator,
                read,
                writes: writes.len() as u32,
            },
        );
        self.declarators.insert(declarator);
        self.reads.insert(read, symbol);
        for &write in writes {
            self.refs.insert(write, symbol);
        }
    }

    #[inline]
    pub(super) fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    #[inline]
    pub(super) fn has_declarator(&self, declarator: NodeId) -> bool {
        self.declarators.contains(declarator)
    }

    /// Records that `conditionals::hoist_assignment` merged two plain
    /// assignments into one, keeping `left` and discarding `right`.
    #[inline]
    pub(super) fn merge(&mut self, left: NodeId, right: NodeId) {
        if self.bindings.is_empty() {
            return;
        }
        if let Some(&symbol) = self.refs.get(&left)
            && self.refs.get(&right) == Some(&symbol)
        {
            self.refs.remove(&right);
            if let Some(entry) = self.bindings.get_mut(&symbol) {
                entry.writes = entry.writes.saturating_sub(1);
            }
        }
    }

    /// Returns `(declarator, sole_read)` when `write` is the only remaining
    /// live write of its tracked binding.
    #[inline]
    pub(super) fn sole_write(&self, write: NodeId) -> Option<(NodeId, NodeId)> {
        if self.bindings.is_empty() {
            return None;
        }
        let &symbol = self.refs.get(&write)?;
        let entry = self.bindings.get(&symbol)?;
        (entry.writes == 1).then_some((entry.declarator, entry.read))
    }

    /// Invalidates any tracked single-read binding whose sole read is `read`
    /// when a rewrite duplicates that read.
    pub(super) fn invalidate_read(&mut self, read: NodeId) {
        if self.reads.is_empty() {
            return;
        }
        if let Some(symbol) = self.reads.remove(&read)
            && let Some(entry) = self.bindings.remove(&symbol)
        {
            self.declarators.remove(entry.declarator);
        }
    }
}

/// The index of `Array` in [`stable_global_index`].
pub(super) const ARRAY_INDEX: usize = 1;

/// The index of `Math` in [`stable_global_index`].
pub(super) const MATH_INDEX: usize = 2;

/// The index of `Number` in [`stable_global_index`].
pub(super) const NUMBER_INDEX: usize = 4;

/// The index of `String` in [`stable_global_index`].
pub(super) const STRING_INDEX: usize = 5;

/// Returns the index of `name` if it is a standard global whose reads are
/// stable when the program does not assign it, with `pristine_globals`.
///
/// The first `STABLE_NAMESPACES` indices also have only data properties,
/// unlike `RegExp`, whose legacy static properties such as `RegExp.$1` change
/// when a regular expression runs.
#[inline]
pub(super) fn stable_global_index(name: &[u8]) -> Option<usize> {
    let first = *name.first()?;
    if !(b'A'..=b'W').contains(&first) {
        return None;
    }
    Some(match name {
        b"Object" => 0,
        b"Array" => 1,
        b"Math" => MATH_INDEX,
        b"JSON" => 3,
        b"Number" => NUMBER_INDEX,
        b"String" => STRING_INDEX,
        b"Symbol" => 6,
        b"Reflect" => 7,
        b"Promise" => 8,
        b"Boolean" => 9,
        b"Date" => 10,
        b"Error" => 11,
        b"Map" => 12,
        b"Set" => 13,
        b"WeakMap" => 14,
        b"WeakSet" => 15,
        b"RegExp" => 16,
        b"BigInt" => 17,
        _ => return None,
    })
}

/// The number of indices at the start of [`stable_global_index`] whose static
/// properties are data.
pub(super) const STABLE_NAMESPACES: usize = 9;

impl Collapse {
    /// Records the read of each binding whose initializer can move into it,
    /// the bindings with a second read that the traversal can remove, and
    /// uninitialized single-read bindings whose final assignment can drop.
    pub(super) fn set_reads(
        &mut self,
        reads: FxHashMap<NodeId, NodeId>,
        pairs: FxHashMap<NodeId, (NodeId, NodeId)>,
        groups: FxHashMap<NodeId, Box<[NodeId]>>,
        single_writes: SingleWrites,
        flags: &mut NodeFlags,
    ) {
        for &binding in reads.keys() {
            flags.set_collapse_binding(binding);
        }
        for &binding in pairs.keys().chain(groups.keys()) {
            flags.set_collapse_pair_binding(binding);
        }
        self.reads = reads;
        self.pairs = pairs;
        self.groups = groups;
        self.invalidated_reads = IdSet::default();
        self.single_writes = RefCell::new(single_writes);
    }

    /// Invalidates any single- or two-read collapse plan targeting `read` when
    /// a rewrite duplicates `read`.
    pub(super) fn invalidate_read(&mut self, read: NodeId) {
        if !self.reads.is_empty() || !self.pairs.is_empty() || !self.groups.is_empty() {
            self.invalidated_reads.insert(read);
        }
        self.single_writes.get_mut().invalidate_read(read);
    }
}

const RULE_NONE: u32 = 0;
const RULE_ALWAYS_STABLE: u32 = 1;
const RULE_TAG_MASK: u32 = 0b11 << 30;
const RULE_PAYLOAD_MASK: u32 = !RULE_TAG_MASK;
const RULE_TAG_VAR: u32 = 0b01 << 30;
const RULE_TAG_BLOCK_SCOPED: u32 = 0b10 << 30;
const RULE_NO_FN: u32 = RULE_PAYLOAD_MASK;

#[derive(Clone, Copy)]
struct BlockScopedRule {
    end: u32,
    boundary: Option<ScopeId>,
    #[cfg(debug_assertions)]
    decl_scope: ScopeId,
}

/// Collects `Collapse` within the symbol and reference scans of the analysis.
#[derive(Default)]
pub(super) struct Builder {
    /// Per-symbol stability rule indexed by `SymbolId`:
    /// - `RULE_NONE` (`0`): not eligible or written
    /// - `RULE_ALWAYS_STABLE` (`1`): always stable (`Plain` or `Parameter` with `start == 0`)
    /// - `2..=RULE_PAYLOAD_MASK`: `Parameter` / `catch` binding initialized from `rule - 1`
    /// - `RULE_TAG_VAR | fn_id`: function-scoped `var` with enclosing function `fn_id`
    /// - `RULE_TAG_BLOCK_SCOPED | idx`: local lexical binding in `block_scoped[idx]`
    rules: Vec<u32>,
    /// Whether `rules` has at least one initialized-symbol entry.
    has_init_rules: bool,
    /// Parameter symbols with their declaration scopes, cleared in `finish`
    /// when their enclosing function uses `arguments`.
    param_scopes: Vec<(SymbolId, ScopeId)>,
    /// Local lexical bindings eligible for `stable_bases` if never written.
    block_scoped: Vec<BlockScopedRule>,
    /// Symbols whose writes `collapse_vars` can move.
    assignable: IdSet<SymbolId>,
    /// Whether reads of [`stable_global_index`] globals can be stable.
    pristine_globals: bool,
    /// Reads of [`stable_global_index`] globals, with the index of the name.
    global_reads: Vec<(NodeId, usize)>,
    /// The [`stable_global_index`] globals that the program assigns.
    written_globals: u32,
}

impl Builder {
    pub(super) fn new(pristine_globals: bool, symbol_count: usize) -> Self {
        Self {
            rules: vec![RULE_NONE; symbol_count],
            assignable: IdSet::with_capacity(symbol_count),
            pristine_globals,
            ..Self::default()
        }
    }

    /// Classifies a used symbol with a single declaration that dynamic lookup
    /// cannot see.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn symbol(
        &mut self,
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        scopes: &ScopeInfo,
        starts: &mut ParameterStarts<'_>,
        symbol: SymbolId,
        name: AstWtf8,
        flags: SymbolFlags,
        declaration: Declaration,
        is_global: bool,
    ) {
        if is_global && declaration.flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR) {
            return;
        }
        // A write to a function expression's name is ignored outside strict
        // code. An assignment in place of `__proto__` in `{ __proto__ }`
        // would set the prototype.
        if flags.intersects(
            SymbolFlags::FUNCTION_SCOPED_VAR
                | SymbolFlags::BLOCK_SCOPED_VAR
                | SymbolFlags::PARAMETER
                | SymbolFlags::CATCH_VAR
                | SymbolFlags::FUNCTION,
        ) && !flags.intersects(
            SymbolFlags::FUNCTION_EXPRESSION
                | SymbolFlags::CONST_VAR
                | SymbolFlags::CLASS
                | SymbolFlags::CLASS_EXPRESSION
                | SymbolFlags::IMPORT
                | SymbolFlags::IMPORT_EQUALS,
        ) && (name.len() != 9 || ast.get_wtf8(name).as_bytes() != b"__proto__")
        {
            self.assignable.insert(symbol);
        }
        // A function declaration of a script is also a property of the
        // global object, which other code can assign, so its reads are not
        // stable. A call can resume a generator, which then runs the
        // declarators of its `var` names; they are not write references.
        if !is_initialized(flags)
            || is_global && declaration.flags.contains(SymbolFlags::FUNCTION)
            || flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR)
                && scopes.in_generator(declaration.scope)
        {
            return;
        }
        let rule = if declaration
            .flags
            .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
        {
            let Some(start) = starts.get(ast, semantic, declaration.scope) else {
                return;
            };
            if declaration.flags.contains(SymbolFlags::PARAMETER) {
                self.param_scopes.push((symbol, declaration.scope));
            }
            if start == 0 {
                RULE_ALWAYS_STABLE
            } else {
                debug_assert!(start < RULE_PAYLOAD_MASK);
                start + 1
            }
        } else if flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR) {
            let fn_id = scopes
                .enclosing_function(declaration.scope)
                .map_or(RULE_NO_FN, |id| {
                    let index = id.index() as u32;
                    debug_assert!(index < RULE_NO_FN);
                    index
                });
            RULE_TAG_VAR | fn_id
        } else {
            RULE_ALWAYS_STABLE
        };
        self.rules[symbol.index()] = rule;
        self.has_init_rules = true;
    }

    /// Records a local lexical binding whose post-declaration reads in the
    /// same function/class boundary become `stable_bases` if never written.
    #[inline]
    pub(super) fn record_block_scoped(
        &mut self,
        symbol: SymbolId,
        end: u32,
        boundary: Option<ScopeId>,
        #[cfg(debug_assertions)] decl_scope: ScopeId,
    ) {
        let index = self.block_scoped.len() as u32;
        debug_assert!(index <= RULE_PAYLOAD_MASK);
        debug_assert_eq!(self.rules[symbol.index()], RULE_NONE);
        self.block_scoped.push(BlockScopedRule {
            end,
            boundary,
            #[cfg(debug_assertions)]
            decl_scope,
        });
        self.rules[symbol.index()] = RULE_TAG_BLOCK_SCOPED | index;
    }

    /// Records a read shadowed by a `with` or direct `eval` scope.
    #[inline]
    pub(super) fn record_dynamic(&self, node: NodeId, collapse: &mut Collapse) {
        collapse.dynamic.insert(node);
    }

    /// Records an unresolved reference against `stable_global_index`.
    #[inline]
    pub(super) fn record_unresolved(
        &mut self,
        ast: &Ast<'_>,
        dynamic: &DynamicScopes,
        reference: Reference,
        name: &str,
    ) {
        if self.pristine_globals
            && let Some(index) = stable_global_index(name.as_bytes())
        {
            if reference.flags.is_write() {
                self.written_globals |= 1 << index;
            } else if (dynamic.is_empty() || !dynamic.shadows(reference.scope))
                && ast.node_kind(reference.node) == NodeKind::IdentifierReference
            {
                self.global_reads.push((reference.node, index));
            }
        }
    }

    /// Records a resolved write reference.
    #[inline]
    pub(super) fn record_write(
        &mut self,
        symbol: SymbolId,
        node: NodeId,
        flags_slice: &mut [u8],
        any_assignable: &mut bool,
    ) {
        self.rules[symbol.index()] = RULE_NONE;
        if self.assignable.contains(symbol) {
            flags_slice[node.index()] |= EXPR_COLLAPSE_ASSIGNABLE;
            *any_assignable = true;
        }
    }

    /// Records the reads of symbols that nothing writes as stable, and fills
    /// `stable_bases` for unwritten local lexical bindings by iterating active
    /// symbol rules and their use lists.
    ///
    /// `arguments` aliases the parameters of the functions in
    /// `own_arguments` outside strict code, so code that reaches it can
    /// write them.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn finish(
        mut self,
        semantic: &Semantic<'_>,
        order: &TreeOrder,
        scopes: &ScopeInfo,
        dynamic: &DynamicScopes,
        in_function: &IdSet<SymbolId>,
        own_arguments: &IdSet<NodeId>,
        has_own_arguments: bool,
        node_count: usize,
        patched_globals: u32,
        safe_global_reads: &IdSet<NodeId>,
        track_stable_bases: bool,
        collapse: &mut Collapse,
        flags: &mut NodeFlags,
    ) {
        let has_globals = dynamic.is_empty() && !self.global_reads.is_empty();
        // A direct `eval` or a `with` statement can assign any global.
        if has_globals {
            let mut written = self.written_globals | patched_globals;
            for &(node, index) in &self.global_reads {
                if written & (1 << index) == 0 && !safe_global_reads.contains(node) {
                    written |= 1 << index;
                }
            }
            let mut namespaces_grown = false;
            for (node, index) in self.global_reads {
                if written & (1 << index) == 0 {
                    flags.set_collapse_stable(node);
                    if index < STABLE_NAMESPACES {
                        if !namespaces_grown {
                            collapse.namespaces.grow_to(node_count);
                            namespaces_grown = true;
                        }
                        collapse.namespaces.insert(node);
                    }
                }
            }
        }
        if !self.has_init_rules && self.block_scoped.is_empty() {
            return;
        }
        if has_own_arguments {
            for (symbol, scope) in self.param_scopes {
                if own_arguments.contains(semantic.scope(scope).node) {
                    self.rules[symbol.index()] = RULE_NONE;
                }
            }
        }
        let slice = flags.bulk_mut(node_count, P_COLLAPSE_STABLE);
        let mut any_captured = false;
        let mut any_stable_base = false;
        for (index, &rule) in self.rules.iter().enumerate() {
            if rule == RULE_NONE {
                continue;
            }
            let symbol = SymbolId::from_usize(index);
            let uses = semantic.uses(symbol);
            debug_assert!(!uses.is_empty());
            if rule == RULE_ALWAYS_STABLE {
                let stable_bits = if track_stable_bases && in_function.contains(symbol) {
                    EXPR_COLLAPSE_STABLE | EXPR_STABLE_BASE
                } else {
                    EXPR_COLLAPSE_STABLE
                };
                let mut marked = false;
                for &ref_id in uses {
                    let reference = semantic.reference(ref_id);
                    debug_assert_eq!(reference.symbol, Some(symbol));
                    if reference.flags.is_read_only() {
                        #[cfg(debug_assertions)]
                        debug_assert_eq!(
                            track_stable_bases
                                && (slice[reference.node.index()] & EXPR_LOCAL_REF != 0),
                            stable_bits & EXPR_STABLE_BASE != 0
                        );
                        slice[reference.node.index()] |= stable_bits;
                        marked = true;
                    }
                }
                if marked && stable_bits != EXPR_COLLAPSE_STABLE {
                    any_stable_base = true;
                }
            } else {
                match rule & RULE_TAG_MASK {
                    RULE_TAG_BLOCK_SCOPED => {
                        let info = self.block_scoped[(rule & RULE_PAYLOAD_MASK) as usize];
                        let mut marked = false;
                        for &ref_id in uses {
                            let reference = semantic.reference(ref_id);
                            debug_assert_eq!(reference.symbol, Some(symbol));
                            if !reference.flags.is_read_only() {
                                continue;
                            }
                            let same_boundary =
                                scopes.enclosing_boundary(reference.scope) == info.boundary;
                            #[cfg(debug_assertions)]
                            debug_assert_eq!(
                                !same_boundary,
                                super::candidates::crosses_closure_or_class(
                                    semantic,
                                    reference.scope,
                                    info.decl_scope
                                )
                            );
                            if same_boundary && order.start(reference.node) >= info.end {
                                slice[reference.node.index()] |= EXPR_STABLE_BASE;
                                marked = true;
                            }
                        }
                        if marked {
                            any_stable_base = true;
                        }
                    }
                    RULE_TAG_VAR => {
                        let payload = rule & RULE_PAYLOAD_MASK;
                        let declared_fn =
                            (payload != RULE_NO_FN).then(|| ScopeId::from_usize(payload as usize));
                        let stable_bits = if track_stable_bases && in_function.contains(symbol) {
                            EXPR_COLLAPSE_STABLE | EXPR_STABLE_BASE
                        } else {
                            EXPR_COLLAPSE_STABLE
                        };
                        let mut marked_stable = false;
                        let mut marked_captured = false;
                        for &ref_id in uses {
                            let reference = semantic.reference(ref_id);
                            debug_assert_eq!(reference.symbol, Some(symbol));
                            if !reference.flags.is_read_only() {
                                continue;
                            }
                            let ref_fn = scopes.enclosing_function(reference.scope);
                            if ref_fn.is_some() && ref_fn != declared_fn {
                                slice[reference.node.index()] |= EXPR_COLLAPSE_CAPTURED;
                                marked_captured = true;
                            } else {
                                #[cfg(debug_assertions)]
                                debug_assert_eq!(
                                    track_stable_bases
                                        && (slice[reference.node.index()] & EXPR_LOCAL_REF != 0),
                                    stable_bits & EXPR_STABLE_BASE != 0
                                );
                                slice[reference.node.index()] |= stable_bits;
                                marked_stable = true;
                            }
                        }
                        if marked_captured {
                            any_captured = true;
                        }
                        if marked_stable && stable_bits != EXPR_COLLAPSE_STABLE {
                            any_stable_base = true;
                        }
                    }
                    _ => {
                        let start = rule - 1;
                        let stable_bits = if track_stable_bases && in_function.contains(symbol) {
                            EXPR_COLLAPSE_STABLE | EXPR_STABLE_BASE
                        } else {
                            EXPR_COLLAPSE_STABLE
                        };
                        let mut marked = false;
                        for &ref_id in uses {
                            let reference = semantic.reference(ref_id);
                            debug_assert_eq!(reference.symbol, Some(symbol));
                            if reference.flags.is_read_only()
                                && order.start(reference.node) >= start
                            {
                                #[cfg(debug_assertions)]
                                debug_assert_eq!(
                                    track_stable_bases
                                        && (slice[reference.node.index()] & EXPR_LOCAL_REF != 0),
                                    stable_bits & EXPR_STABLE_BASE != 0
                                );
                                slice[reference.node.index()] |= stable_bits;
                                marked = true;
                            }
                        }
                        if marked && stable_bits != EXPR_COLLAPSE_STABLE {
                            any_stable_base = true;
                        }
                    }
                }
            }
        }
        if any_captured {
            flags.mark_present(P_COLLAPSE_CAPTURED);
        }
        if any_stable_base {
            flags.mark_present(P_STABLE_BASE);
        }
    }
}

/// A declarator or an expression item of a statement list or a sequence.
#[derive(Clone, Copy)]
enum Item {
    Declarator(VariableDeclarator),
    Expr(Expr),
}

/// A value that a read in later code can take.
#[derive(Clone, Copy)]
struct Pending {
    /// The index of the item that holds the value.
    item: usize,
    /// The item index of an uninitialized declarator removed together with
    /// `item` when a sole remaining assignment drops its target.
    drop_declarator: Option<usize>,
    search: Search,
}

/// The read to replace, and the value that replaces it.
#[derive(Clone, Copy)]
struct Search {
    target: Option<Target>,
    /// A declarator's initializer, or an assignment.
    value: Expr,
    /// Whether the value must run before any other code of the target. A
    /// value without side effects and reads can run later.
    strict: bool,
    /// Whether the value can replace a callee or a tag: a member expression
    /// there would pass its object as `this`.
    callee: bool,
    /// Whether the value can suspend its function with `await` or `yield`.
    suspends: bool,
}

#[derive(Clone, Copy)]
enum Target {
    /// The only read of a variable.
    Read(NodeId),
    /// The first read of an assigned name. Items of one list or sequence
    /// are in one scope, so the name resolves to the assigned binding.
    Name(AstUtf8),
    /// The reads of the values in `PureReads`, which one walk moves
    /// together.
    Pure,
}

/// The values without side effects and reads that one walk moves into a
/// target, by read. Each such value moves into its read wherever the target
/// always runs it, so one walk finds them all.
#[derive(Default)]
pub(super) struct PureReads {
    reads: FxHashMap<NodeId, (Search, usize)>,
    /// The indices in `Buffers::pure` of the values that moved.
    moved: Vec<usize>,
}

impl Search {
    #[inline]
    fn matches(&self, ast: &Ast<'_>, expr: Expr) -> bool {
        match self.target {
            None | Some(Target::Pure) => false,
            Some(Target::Read(node)) => {
                expr.node_id() == node
                    && matches!(ast.expr_data(expr), ExprData::IdentifierReference(_))
            }
            Some(Target::Name(name)) => {
                let ExprData::IdentifierReference(reference) = ast.expr_data(expr) else {
                    return false;
                };
                let ref_name = reference.name(ast);
                ref_name.len() == name.len() && ast.get_utf8(ref_name) == ast.get_utf8(name)
            }
        }
    }
}

/// The result of evaluating an expression in search of the read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Walk {
    /// The read was replaced. Holds the expression that replaces the walked
    /// one, if it is not the walked one.
    Found(Option<Expr>),
    /// The expression has no effects that a moved value can observe or
    /// change.
    Clean,
    /// The expression may have such effects.
    Dirty,
    /// The read cannot be replaced because an earlier expression may have
    /// observable effects.
    Fail,
    /// The read was refused by a position-specific constraint (such as
    /// `typeof` on an identifier), so cleanliness of the expression is
    /// unknown.
    Refused,
}

/// Reusable buffers of a statement list or sequence scan.
#[derive(Default)]
pub(super) struct Buffers {
    /// The statements of the list, with merged blocks flattened. Removed
    /// statements are `None`.
    statements: Vec<Option<Stmt>>,
    /// The items of the declarations and expression statements, and of a
    /// sequence. Items whose values moved are `None`.
    items: Vec<Option<Item>>,
    /// The statement of each item.
    owners: Vec<usize>,
    /// Pending values that must run before other code of their target, in
    /// order.
    strict: Vec<Pending>,
    /// Pending values without side effects and reads, stored as
    /// `(read_span_start, item_index, pending)` and kept sorted by
    /// `(read_span_start, item_index)` on demand. A target only searches the
    /// values whose read is in its range, so values whose read comes much
    /// later cost nothing in each statement before it.
    pure: Vec<(u32, usize, Pending)>,
    /// Whether `pure` may not be sorted by `(read_span_start, item_index)`.
    pure_unsorted: bool,
    /// Scratch buffer for kept expressions in `collapse_sequence`.
    kept: Vec<Expr>,
    /// Whether the list is the body of a function, a program, or a class
    /// static block, whose function declarations are initialized when the
    /// scope is entered.
    scope_list: bool,
    /// Whether `collapse_leading` rewrote an `if` statement into a
    /// `BlockStatement` that `StatementList::compress` can merge.
    exposed_block: bool,
    /// Item indices of uninitialized declarators tracked by `single_writes`
    /// that appeared earlier in this statement list, by declarator node id.
    uninitialized: FxHashMap<NodeId, usize>,
}

impl Buffers {
    fn clear(&mut self) {
        self.statements.clear();
        self.items.clear();
        self.owners.clear();
        self.strict.clear();
        self.pure.clear();
        self.pure_unsorted = false;
        self.kept.clear();
        self.exposed_block = false;
        self.uninitialized.clear();
    }

    fn clear_pending(&mut self) {
        self.strict.clear();
        self.pure.clear();
        self.pure_unsorted = false;
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.strict.is_empty() && self.pure.is_empty()
    }

    fn push(
        &mut self,
        ast: &Ast<'_>,
        item: Item,
        owner: usize,
        pending: Option<Option<(Search, Option<usize>)>>,
    ) {
        let index = self.items.len();
        self.items.push(Some(item));
        self.owners.push(owner);
        match pending {
            Some(Some((search, drop_declarator))) => {
                let pending = Pending {
                    item: index,
                    drop_declarator,
                    search,
                };
                match search.target {
                    Some(Target::Read(read)) if !search.strict => {
                        let start = ast.span(read).start;
                        if let Some(&(last_start, last_index, _)) = self.pure.last()
                            && (last_start, last_index) > (start, index)
                        {
                            self.pure_unsorted = true;
                        }
                        self.pure.push((start, index, pending));
                    }
                    _ => self.strict.push(pending),
                }
            }
            Some(None) => {}
            // Code that later values cannot move past, except values
            // without side effects and reads.
            None => self.strict.clear(),
        }
    }
}

impl Compressor {
    /// Moves values into later reads of a statement list, and returns the new
    /// list if a statement was removed or replaced.
    ///
    /// With `scope_list`, the list is the body of a function, a program, or
    /// a class static block. Its function declarations do nothing when they
    /// run, so values move past them, as they would after `hoist_funs` moved
    /// the declarations.
    pub(super) fn collapse_list(
        &mut self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
        scope_list: bool,
    ) -> Option<SubRange<Stmt>> {
        if !self.candidates.flags.has_collapse_work() {
            return None;
        }
        // One statement can only move values between its own items.
        if list.len() < 2
            && list.first().is_none_or(|id| {
                !has_items(ast, ast.get_node_in_sub_range(id), self.options.blocks)
            })
        {
            return None;
        }
        let start = self.first_pending(ast, list)?;
        let mut buffers = std::mem::take(&mut self.collapse_buffers);
        buffers.clear();
        buffers.scope_list = scope_list;
        self.flatten_from(ast, list, start, &mut buffers.statements);
        let mut changed = false;
        let stmt_len = buffers.statements.len();
        for index in 0..stmt_len {
            changed |= self.collapse_statement(ast, &mut buffers, index, index + 1 == stmt_len);
        }
        self.collapse_exposed_block |= buffers.exposed_block;
        let list = changed.then(|| rebuild(ast, list, start, self.options.blocks, &mut buffers));
        self.collapse_buffers = buffers;
        // A declaration whose declarators all moved is removed, so the `var`
        // names of the function cannot join it; see `vars::declare`.
        if let Some(Some(scope)) = self.var_scopes.last_mut()
            && scope
                .target
                .is_some_and(|target| target.declarators(ast).is_empty())
        {
            scope.target = None;
        }
        list
    }

    /// Moves assignments into later reads of the sequences that a compressed
    /// statement list built in the leading expressions of its statements,
    /// as the traversal moves them in other sequences. Splitting
    /// `if (a) b = c; else return; if (b) d()` and joining the assignment
    /// into the next test builds `if (b = c, b) d()`.
    pub(super) fn collapse_leading_sequences(&mut self, ast: &mut Ast<'_>, list: SubRange<Stmt>) {
        if !self.candidates.flags.has_collapse_assignable() {
            return;
        }
        for id in list.iter() {
            let statement = ast.get_node_in_sub_range(id);
            let (expr, flags) = match ast.stmt_data(statement) {
                StmtData::ExpressionStatement(statement) => {
                    (statement.expression(ast), TRUTHY | UNUSED)
                }
                StmtData::IfStatement(statement) => (statement.test(ast), TRUTHY),
                StmtData::ReturnStatement(statement) => match statement.argument(ast) {
                    Some(argument) => (argument, 0),
                    None => continue,
                },
                StmtData::ThrowStatement(statement) => (statement.argument(ast), 0),
                StmtData::SwitchStatement(statement) => (statement.discriminant(ast), 0),
                StmtData::ForStatement(statement) => match statement
                    .init(ast)
                    .map(|init| ast.for_statement_init_data(init))
                {
                    Some(ForStatementInitData::Expr(init)) => (init, TRUTHY | UNUSED),
                    _ => continue,
                },
                StmtData::ForInStatement(statement) => (statement.right(ast), 0),
                StmtData::ForOfStatement(statement) => (statement.right(ast), 0),
                _ => continue,
            };
            if !matches!(ast.expr_data(expr), ExprData::SequenceExpression(_)) {
                continue;
            }
            let context = Context::at(ast, expr, flags);
            let Some(collapsed) = self.collapse_sequence(ast, expr, context) else {
                continue;
            };
            match ast.stmt_data(statement) {
                StmtData::ExpressionStatement(statement) => {
                    statement.set_expression(ast, collapsed)
                }
                StmtData::IfStatement(statement) => statement.set_test(ast, collapsed),
                StmtData::ReturnStatement(statement) => {
                    statement.set_argument(ast, Some(collapsed))
                }
                StmtData::ThrowStatement(statement) => statement.set_argument(ast, collapsed),
                StmtData::SwitchStatement(statement) => {
                    statement.set_discriminant(ast, collapsed);
                }
                StmtData::ForStatement(statement) => {
                    statement.set_init(ast, Some(ForStatementInit::Expr(collapsed)));
                }
                StmtData::ForInStatement(statement) => statement.set_right(ast, collapsed),
                StmtData::ForOfStatement(statement) => statement.set_right(ast, collapsed),
                _ => unreachable!(),
            }
        }
    }

    /// Returns the remaining live read of a two-read binding in `Collapse::pairs`
    /// if the traversal has removed the other read and neither read has been
    /// invalidated.
    #[inline]
    fn active_pair_read(&self, binding: NodeId) -> Option<NodeId> {
        let collapse = &self.candidates.collapse;
        let Some(&(first, second)) = collapse.pairs.get(&binding) else {
            return self.active_group_read(binding);
        };
        if !collapse.invalidated_reads.is_known_empty()
            && (collapse.invalidated_reads.contains(first)
                || collapse.invalidated_reads.contains(second))
        {
            return None;
        }
        let removed = self.removed_reads.borrow();
        if removed.contains(second) {
            Some(first)
        } else if removed.contains(first) {
            Some(second)
        } else {
            None
        }
    }

    /// Returns the remaining live read of a binding in `Collapse::groups` if
    /// the traversal has removed all its other reads and none of its reads
    /// has been invalidated.
    #[cold]
    #[inline(never)]
    fn active_group_read(&self, binding: NodeId) -> Option<NodeId> {
        let collapse = &self.candidates.collapse;
        let reads = collapse.groups.get(&binding)?;
        if !collapse.invalidated_reads.is_known_empty()
            && reads
                .iter()
                .any(|&read| collapse.invalidated_reads.contains(read))
        {
            return None;
        }
        let removed = self.removed_reads.borrow();
        let mut live = reads.iter().filter(|&&read| !removed.contains(read));
        match (live.next(), live.next()) {
            (Some(&read), None) => Some(read),
            _ => None,
        }
    }

    /// Returns the index in `list` from which the collapse scan must start:
    /// the earliest statement before the first pending statement that holds an
    /// uninitialized declarator tracked by `single_writes`, or the index of
    /// the first pending statement itself; `None` when no statement holds a
    /// pending value.
    fn first_pending(&self, ast: &Ast<'_>, list: SubRange<Stmt>) -> Option<usize> {
        let len = list.len();
        let has_removed = self.removed_reads.borrow().len() > 0;
        let single_writes = self.candidates.collapse.single_writes.borrow();
        let track_uninit = !single_writes.is_empty();
        let mut earliest_uninit: Option<usize> = None;
        for (index, id) in list.iter().enumerate() {
            let statement = ast.get_node_in_sub_range(id);
            let need_uninit = track_uninit && earliest_uninit.is_none();
            let (pending, has_uninit) = self.scan_stmt_for_pending(
                ast,
                statement,
                index + 1 == len,
                has_removed,
                need_uninit.then_some(&*single_writes),
            );
            if pending {
                return Some(earliest_uninit.unwrap_or(index));
            }
            if has_uninit {
                earliest_uninit = Some(index);
            }
        }
        None
    }

    /// Checks whether `statement` holds a value that later code can take, and
    /// when `single_writes` is `Some`, also whether it holds an uninitialized
    /// declarator tracked by `single_writes`. When `is_tail` is true,
    /// `statement` ends the whole list, so a trailing expression statement or
    /// final declarator has nothing after it to collapse into.
    fn scan_stmt_for_pending(
        &self,
        ast: &Ast<'_>,
        statement: Stmt,
        is_tail: bool,
        has_removed: bool,
        single_writes: Option<&SingleWrites>,
    ) -> (bool, bool) {
        match ast.stmt_data(statement) {
            StmtData::ExpressionStatement(expression_statement) => {
                if is_tail {
                    return (false, false);
                }
                let expression = expression_statement.expression(ast);
                let pending = match ast.expr_data(expression) {
                    ExprData::SequenceExpression(sequence) => sequence
                        .expressions(ast)
                        .iter()
                        .any(|id| self.is_pending_assignment(ast, ast.get_node_in_sub_range(id))),
                    _ => self.is_pending_assignment(ast, expression),
                };
                (pending, false)
            }
            StmtData::Declaration(declaration) => {
                let DeclData::VariableDeclaration(declaration) = ast.decl_data(declaration) else {
                    return (false, false);
                };
                let declarators = declaration.declarators(ast);
                let count = if is_tail {
                    declarators.len().saturating_sub(1)
                } else {
                    declarators.len()
                };
                let flags = &self.candidates.flags;
                let mut has_uninit = false;
                for (i, id) in declarators.iter().enumerate() {
                    let declarator = ast.get_node_in_sub_range(id);
                    if i < count
                        && let BindingPatternData::BindingIdentifier(binding) =
                            ast.binding_pattern_data(declarator.id(ast))
                    {
                        let binding_id = binding.node_id();
                        if flags.is_collapse_binding(binding_id)
                            || (has_removed
                                && flags.is_collapse_pair_binding(binding_id)
                                && self.active_pair_read(binding_id).is_some())
                        {
                            return (true, has_uninit);
                        }
                    }
                    if !has_uninit
                        && let Some(sw) = single_writes
                        && sw.has_declarator(declarator.node_id())
                        && declarator.init(ast).is_none()
                        && !declaration.declare(ast)
                        && matches!(
                            declaration.kind(ast),
                            VariableKind::Var | VariableKind::Let | VariableKind::Const
                        )
                    {
                        has_uninit = true;
                    }
                }
                (false, has_uninit)
            }
            StmtData::BlockStatement(block)
                if self.options.blocks && !statements::declares_lexical(ast, block) =>
            {
                let body = block.body(ast);
                let body_len = body.len();
                let mut has_uninit = false;
                for (i, id) in body.iter().enumerate() {
                    let (pending, uninit) = self.scan_stmt_for_pending(
                        ast,
                        ast.get_node_in_sub_range(id),
                        is_tail && i + 1 == body_len,
                        has_removed,
                        if has_uninit { None } else { single_writes },
                    );
                    if pending {
                        return (true, has_uninit);
                    }
                    has_uninit |= uninit;
                }
                (false, has_uninit)
            }
            _ => (false, false),
        }
    }

    /// Appends the statements of `list` starting at `start`, with the
    /// statements of blocks that the statement list merges.
    fn flatten_from(
        &self,
        ast: &Ast<'_>,
        list: SubRange<Stmt>,
        start: usize,
        statements: &mut Vec<Option<Stmt>>,
    ) {
        for id in list.iter().skip(start) {
            let statement = ast.get_node_in_sub_range(id);
            match ast.stmt_data(statement) {
                StmtData::BlockStatement(block)
                    if self.options.blocks && !statements::declares_lexical(ast, block) =>
                {
                    self.flatten_from(ast, block.body(ast), 0, statements);
                }
                _ => statements.push(Some(statement)),
            }
        }
    }

    /// Moves pending values into the statement at `index`, and adds its
    /// items to the pending values. Returns whether the statement changed.
    fn collapse_statement(
        &mut self,
        ast: &mut Ast<'_>,
        buffers: &mut Buffers,
        index: usize,
        is_tail: bool,
    ) -> bool {
        let Some(statement) = buffers.statements[index] else {
            return false;
        };
        let mut changed = false;
        match ast.stmt_data(statement) {
            StmtData::EmptyStatement(_) => {}
            StmtData::Declaration(declaration)
                if buffers.scope_list
                    && matches!(ast.decl_data(declaration), DeclData::Function(_)) => {}
            StmtData::ExpressionStatement(expression_statement) => {
                let expression = expression_statement.expression(ast);
                let (collapsed, known_clean) =
                    self.collapse_into(ast, buffers, expression, TRUTHY | UNUSED);
                let (expression, known_clean) = if let Some(collapsed) = collapsed {
                    changed = true;
                    if collapsed != expression {
                        expression_statement.set_expression(ast, collapsed);
                    }
                    // An empty statement replaces a statement with nothing
                    // to evaluate.
                    if (self.options.side_effects || self.options.negate_iife)
                        && let Some(replacement) = self.drop_statement_values(ast, statement)
                    {
                        buffers.statements[index] = Some(replacement);
                        return true;
                    }
                    let final_expr = expression_statement.expression(ast);
                    (
                        final_expr,
                        (final_expr == collapsed).then_some(known_clean).flatten(),
                    )
                } else {
                    (expression, known_clean)
                };
                if !is_tail {
                    self.push_expression_items(ast, buffers, index, expression, known_clean);
                }
            }
            StmtData::Declaration(declaration)
                if let DeclData::VariableDeclaration(declaration) = ast.decl_data(declaration)
                    && matches!(
                        declaration.kind(ast),
                        VariableKind::Var | VariableKind::Let | VariableKind::Const
                    )
                    && !declaration.declare(ast) =>
            {
                let declarators = declaration.declarators(ast);
                let decl_len = declarators.len();
                for (decl_idx, id) in declarators.iter().enumerate() {
                    let declarator = ast.get_node_in_sub_range(id);
                    let mut init = declarator.init(ast);
                    if let Some(expr) = init
                        && let (Some(collapsed), _) =
                            self.collapse_into(ast, buffers, expr, NAMING_POSITION)
                    {
                        changed = true;
                        if collapsed != expr {
                            declarator.set_init(ast, Some(collapsed));
                            init = Some(collapsed);
                        }
                        // An unused binding whose initializer lost its side
                        // effects is removed, as a later pass would.
                        if self.removable(ast, declarator) {
                            buffers.push(ast, Item::Declarator(declarator), index, Some(None));
                            *buffers.items.last_mut().unwrap() = None;
                            continue;
                        }
                    }
                    if is_tail && decl_idx + 1 == decl_len {
                        if decl_len > 1 {
                            buffers.push(ast, Item::Declarator(declarator), index, None);
                        }
                        continue;
                    }
                    let pending = self
                        .pending_declarator(ast, declaration, declarator, init)
                        .map(|search| search.map(|search| (search, None)));
                    let item_index = buffers.items.len();
                    buffers.push(ast, Item::Declarator(declarator), index, pending);
                    if init.is_none()
                        && self
                            .candidates
                            .collapse
                            .single_writes
                            .borrow()
                            .has_declarator(declarator.node_id())
                        && !has_comments(
                            ast,
                            ast.span(declarator.node_id()),
                            ast.span(declaration.node_id()).start,
                        )
                    {
                        buffers
                            .uninitialized
                            .insert(declarator.node_id(), item_index);
                    }
                }
            }
            _ => {
                if buffers.is_empty() {
                    return false;
                }
                changed = self.collapse_leading(ast, buffers, index, statement);
                // A rewritten `if` can become an expression statement or block.
                if let Some(replacement) = buffers.statements[index]
                    && replacement != statement
                {
                    if let StmtData::ExpressionStatement(expression_statement) =
                        ast.stmt_data(replacement)
                    {
                        if !is_tail {
                            let expression = expression_statement.expression(ast);
                            self.push_expression_items(ast, buffers, index, expression, None);
                        }
                    } else {
                        if matches!(ast.stmt_data(replacement), StmtData::BlockStatement(_)) {
                            buffers.exposed_block = true;
                        }
                        buffers.clear_pending();
                    }
                } else {
                    buffers.clear_pending();
                }
            }
        }
        changed
    }

    /// Adds the items of the expression of the expression statement at
    /// `index` to the pending values.
    fn push_expression_items(
        &mut self,
        ast: &mut Ast<'_>,
        buffers: &mut Buffers,
        index: usize,
        expression: Expr,
        known_clean: Option<bool>,
    ) {
        if let ExprData::SequenceExpression(sequence) = ast.expr_data(expression) {
            for id in sequence.expressions(ast).iter() {
                let item = ast.get_node_in_sub_range(id);
                let pending = self.pending_item(ast, buffers, item, None);
                buffers.push(ast, Item::Expr(item), index, pending);
            }
        } else {
            let pending = self.pending_item(ast, buffers, expression, known_clean);
            match pending {
                Some(Some(_)) => buffers.push(ast, Item::Expr(expression), index, pending),
                Some(None) => {}
                None => buffers.strict.clear(),
            }
        }
    }

    /// Moves pending values into the expression that a statement other than
    /// a declaration or an expression statement runs first.
    fn collapse_leading(
        &mut self,
        ast: &mut Ast<'_>,
        buffers: &mut Buffers,
        index: usize,
        statement: Stmt,
    ) -> bool {
        match ast.stmt_data(statement) {
            StmtData::IfStatement(if_statement) => {
                let test = if_statement.test(ast);
                let (Some(collapsed), _) = self.collapse_into(ast, buffers, test, TRUTHY) else {
                    return false;
                };
                if collapsed != test {
                    if_statement.set_test(ast, collapsed);
                }
                // The `if` was compressed with its old test.
                if self.options.conditionals
                    && let Some(replacement) = self.compress_if(ast, statement)
                {
                    let replacement = if self.options.side_effects || self.options.negate_iife {
                        self.drop_statement_values(ast, replacement)
                            .unwrap_or(replacement)
                    } else {
                        replacement
                    };
                    buffers.statements[index] = Some(replacement);
                }
                true
            }
            StmtData::ReturnStatement(return_statement) => {
                let Some(argument) = return_statement.argument(ast) else {
                    return false;
                };
                let (Some(collapsed), _) = self.collapse_into(ast, buffers, argument, 0) else {
                    return false;
                };
                return_statement.set_argument(ast, Some(collapsed));
                true
            }
            StmtData::ThrowStatement(throw_statement) => {
                let argument = throw_statement.argument(ast);
                let (Some(collapsed), _) = self.collapse_into(ast, buffers, argument, 0) else {
                    return false;
                };
                throw_statement.set_argument(ast, collapsed);
                true
            }
            StmtData::SwitchStatement(switch_statement) => {
                let discriminant = switch_statement.discriminant(ast);
                let (Some(collapsed), _) = self.collapse_into(ast, buffers, discriminant, 0) else {
                    return false;
                };
                switch_statement.set_discriminant(ast, collapsed);
                true
            }
            StmtData::ForStatement(for_statement) => {
                match for_statement
                    .init(ast)
                    .map(|init| ast.for_statement_init_data(init))
                {
                    Some(ForStatementInitData::Expr(init)) => {
                        let (Some(collapsed), _) =
                            self.collapse_into(ast, buffers, init, TRUTHY | UNUSED)
                        else {
                            return false;
                        };
                        for_statement.set_init(ast, Some(ForStatementInit::Expr(collapsed)));
                        true
                    }
                    // A lexical declaration is in the scope of the loop, where
                    // a moved value could read its names.
                    Some(ForStatementInitData::VariableDeclaration(declaration))
                        if declaration.kind(ast) == VariableKind::Var =>
                    {
                        self.collapse_first_init(ast, buffers, declaration)
                    }
                    _ => false,
                }
            }
            StmtData::ForInStatement(for_in) => {
                if !is_plain_loop_left(ast, ast.for_statement_left_data(for_in.left(ast))) {
                    return false;
                }
                let right = for_in.right(ast);
                let (Some(collapsed), _) = self.collapse_into(ast, buffers, right, 0) else {
                    return false;
                };
                for_in.set_right(ast, collapsed);
                true
            }
            StmtData::ForOfStatement(for_of) => {
                if !is_plain_loop_left(ast, ast.for_statement_left_data(for_of.left(ast))) {
                    return false;
                }
                let right = for_of.right(ast);
                let (Some(collapsed), _) = self.collapse_into(ast, buffers, right, 0) else {
                    return false;
                };
                for_of.set_right(ast, collapsed);
                true
            }
            _ => false,
        }
    }

    /// Moves pending values into the first initializer of a `var`
    /// declaration in a loop head. Later initializers run after a write.
    fn collapse_first_init(
        &mut self,
        ast: &mut Ast<'_>,
        buffers: &mut Buffers,
        declaration: VariableDeclaration,
    ) -> bool {
        for id in declaration.declarators(ast).iter() {
            let declarator = ast.get_node_in_sub_range(id);
            let Some(init) = declarator.init(ast) else {
                if matches!(
                    ast.binding_pattern_data(declarator.id(ast)),
                    BindingPatternData::BindingIdentifier(_)
                ) {
                    continue;
                }
                return false;
            };
            let (Some(collapsed), _) = self.collapse_into(ast, buffers, init, NAMING_POSITION)
            else {
                return false;
            };
            declarator.set_init(ast, Some(collapsed));
            return true;
        }
        false
    }

    /// Moves the pending values into reads in `target`. Returns the
    /// expression that replaces `target` if a value moved, together with a
    /// known cleanliness result for the final expression when a strict pending
    /// walk already determined it (avoiding a second `is_clean` walk in
    /// `pending_item`).
    ///
    /// Values without side effects and reads move first, as if an earlier
    /// pass had moved them. The others move most recent first: a value that
    /// stays runs before `target`, so an older value cannot move past it.
    ///
    /// `flags` describe how the statement uses the value of `target`; see
    /// `booleans::child_flags`.
    fn collapse_into(
        &mut self,
        ast: &mut Ast<'_>,
        buffers: &mut Buffers,
        target: Expr,
        flags: Flags,
    ) -> (Option<Expr>, Option<bool>) {
        if buffers.is_empty() {
            return (None, None);
        }
        let mut current = target;
        let mut collapsed = false;
        // Values without side effects and reads can only move into a read
        // in `target`: a read in a value that moved into it was searched in
        // the statement of the value. One walk moves them all.
        if !buffers.pure.is_empty() {
            if buffers.pure_unsorted {
                buffers
                    .pure
                    .sort_unstable_by_key(|&(start, index, _)| (start, index));
                buffers.pure_unsorted = false;
            }
            let span = ast.span(target.node_id());
            // A sequence that ends with a value that moved from earlier code has
            // a span that ends before it starts and does not cover its reads, so
            // all values are searched.
            let (lo, hi) = if span.start <= span.end {
                let lo = buffers
                    .pure
                    .partition_point(|&(start, _, _)| start < span.start);
                let hi = lo + buffers.pure[lo..].partition_point(|&(start, _, _)| start < span.end);
                (lo, hi)
            } else {
                (0, buffers.pure.len())
            };
            match hi - lo {
                0 => {}
                1 => {
                    let (_, _, pending) = buffers.pure[lo];
                    if let Walk::Found(replacement) =
                        self.walk(ast, &pending.search, current, flags)
                    {
                        collapsed = true;
                        if let Some(replacement) = replacement {
                            current = replacement;
                        }
                        buffers.pure.remove(lo);
                        buffers.items[pending.item] = None;
                    }
                }
                _ => {
                    let search = Search {
                        target: Some(Target::Pure),
                        value: target,
                        strict: false,
                        callee: true,
                        suspends: false,
                    };
                    // Compressing a sequence again can move values in it.
                    let outer = if self.collapse_depth > 0 {
                        Some(std::mem::take(&mut self.collapse_pure))
                    } else {
                        self.collapse_pure.reads.clear();
                        self.collapse_pure.moved.clear();
                        None
                    };
                    for (offset, &(_, _, pending)) in buffers.pure[lo..hi].iter().enumerate() {
                        if let Some(Target::Read(read)) = pending.search.target {
                            self.collapse_pure
                                .reads
                                .insert(read, (pending.search, lo + offset));
                        }
                    }
                    let walk = self.walk(ast, &search, current, flags);
                    if let Walk::Found(replacement) = walk {
                        collapsed = true;
                        if let Some(replacement) = replacement {
                            current = replacement;
                        }
                        if !self.collapse_pure.moved.is_empty() {
                            for &idx in &self.collapse_pure.moved {
                                let (_, item, _) = &mut buffers.pure[idx];
                                buffers.items[*item] = None;
                                *item = usize::MAX;
                            }
                            buffers.pure.retain(|&(_, item, _)| item != usize::MAX);
                        }
                    }
                    if let Some(outer) = outer {
                        self.collapse_pure = outer;
                    } else {
                        self.collapse_pure.reads.clear();
                        self.collapse_pure.moved.clear();
                    }
                }
            }
        }
        // A value that stays runs before `target`, so an older value
        // cannot move past it.
        let mut known_clean: Option<bool> = None;
        while let Some(&pending) = buffers.strict.last() {
            debug_assert!(pending.search.strict);
            // Moved values come from code before `target`, so a read after
            // its end is not in it, unless the span is inverted as above.
            let span = ast.span(current.node_id());
            if let Some(Target::Read(read)) = pending.search.target
                && span.start <= span.end
                && ast.span(read).start >= span.end
            {
                break;
            }
            let mut drop_declarator = pending.drop_declarator;
            let walk = self.walk(ast, &pending.search, current, flags);
            let Walk::Found(replacement) = (match walk {
                Walk::Found(_) => walk,
                _ if drop_declarator.is_some()
                    && matches!(
                        ast.expr_data(skip_parentheses(ast, pending.search.value)),
                        ExprData::IdentifierReference(_)
                    )
                    && let Some(Item::Expr(item)) = buffers.items[pending.item]
                    && let Some(fallback) = self.pending_assignment(ast, item) =>
                {
                    drop_declarator = None;
                    self.walk(ast, &fallback, current, flags)
                }
                other => other,
            }) else {
                // `pending` stays in `buffers.strict`, so its `walk` result on
                // `current` already tells whether `current` is clean for the
                // remaining strict stack.
                known_clean = match walk {
                    Walk::Dirty | Walk::Fail => Some(false),
                    Walk::Clean
                        if pending.search.suspends
                            || !buffers.strict.iter().any(|p| p.search.suspends) =>
                    {
                        Some(true)
                    }
                    _ => None,
                };
                break;
            };
            collapsed = true;
            if let Some(replacement) = replacement {
                current = replacement;
            }
            buffers.strict.pop();
            buffers.items[pending.item] = None;
            if let Some(declarator) = drop_declarator {
                buffers.items[declarator] = None;
            }
        }
        (collapsed.then_some(current), known_clean)
    }

    /// The value of a declarator that a later read can take: `Some(None)`
    /// for a `var` declarator without initializer, which runs no code, and
    /// `None` for a declarator that later values cannot move past.
    fn pending_declarator(
        &self,
        ast: &Ast<'_>,
        declaration: VariableDeclaration,
        declarator: VariableDeclarator,
        init: Option<Expr>,
    ) -> Option<Option<Search>> {
        let BindingPatternData::BindingIdentifier(binding) =
            ast.binding_pattern_data(declarator.id(ast))
        else {
            return None;
        };
        let Some(init) = init else {
            return (declaration.kind(ast) == VariableKind::Var).then_some(None);
        };
        let collapse = &self.candidates.collapse;
        let flags = &self.candidates.flags;
        let binding_id = binding.node_id();
        let read = if flags.is_collapse_binding(binding_id) {
            let &read = collapse.reads.get(&binding_id)?;
            if !collapse.invalidated_reads.is_known_empty()
                && collapse.invalidated_reads.contains(read)
            {
                return None;
            }
            read
        } else if flags.is_collapse_pair_binding(binding_id)
            && self.removed_reads.borrow().len() > 0
        {
            self.active_pair_read(binding_id)?
        } else {
            return None;
        };
        // An anonymous function or class takes its name from the binding.
        if crate::mangle::takes_name(
            ast,
            init,
            self.options.keep_fn_names,
            self.options.keep_class_names,
        ) {
            return None;
        }
        let start = ast.span(declaration.node_id()).start;
        if has_comments(ast, ast.span(declarator.node_id()), start) {
            return None;
        }
        Some(Some(Search {
            target: Some(Target::Read(read)),
            value: init,
            strict: may_have_side_effects(ast, init),
            callee: !is_member(ast, init)
                && !collapse
                    .dynamic
                    .contains(skip_parentheses(ast, init).node_id()),
            suspends: self.expr_suspends(ast, init),
        }))
    }

    /// The value of an expression item that a later read can take:
    /// `Some(None)` for an item without effects, which values can move
    /// past, and `None` for other items that are not assignments to a local
    /// variable.
    fn pending_item(
        &mut self,
        ast: &mut Ast<'_>,
        buffers: &Buffers,
        item: Expr,
        known_clean: Option<bool>,
    ) -> Option<Option<(Search, Option<usize>)>> {
        if let Some((search, declarator)) = self.pending_droppable_assignment(ast, buffers, item) {
            return Some(Some((search, Some(declarator))));
        }
        if let Some(search) = self.pending_assignment(ast, item) {
            return Some(Some((search, None)));
        }
        // Only values that must run first stop at an item.
        if buffers.strict.is_empty() {
            return None;
        }
        let clean = match known_clean {
            Some(clean) => clean,
            None => {
                let suspends = buffers.strict.iter().any(|pending| pending.search.suspends);
                self.is_clean(ast, item, suspends)
            }
        };
        clean.then_some(None)
    }

    /// If `item` is the sole remaining plain assignment to an uninitialized
    /// single-read local variable whose declarator is in `buffers`, returns
    /// the search that moves its right-hand side and the item index of the
    /// declarator to remove with it.
    fn pending_droppable_assignment(
        &self,
        ast: &Ast<'_>,
        buffers: &Buffers,
        item: Expr,
    ) -> Option<(Search, usize)> {
        if buffers.uninitialized.is_empty() {
            return None;
        }
        let ExprData::AssignmentExpression(assignment) = ast.expr_data(skip_parentheses(ast, item))
        else {
            return None;
        };
        if assignment.operator(ast) != AssignmentOperator::Assign {
            return None;
        }
        let AssignmentTargetData::SimpleAssignmentTarget(target) =
            ast.assignment_target_data(assignment.left(ast))
        else {
            return None;
        };
        let SimpleAssignmentTargetData::IdentifierReference(reference) =
            ast.simple_assignment_target_data(target)
        else {
            return None;
        };
        let (declarator, read) = self
            .candidates
            .collapse
            .single_writes
            .borrow()
            .sole_write(reference.node_id())?;
        let &declarator_item = buffers.uninitialized.get(&declarator)?;
        let span = ast.span(item.node_id());
        if has_comments(ast, span, span.start) {
            return None;
        }
        let value = assignment.right(ast);
        if crate::mangle::takes_name(
            ast,
            value,
            self.options.keep_fn_names,
            self.options.keep_class_names,
        ) {
            return None;
        }
        let collapse = &self.candidates.collapse;
        Some((
            Search {
                target: Some(Target::Read(read)),
                value,
                strict: true,
                callee: !is_member(ast, value)
                    && !collapse
                        .dynamic
                        .contains(skip_parentheses(ast, value).node_id()),
                suspends: self.expr_suspends(ast, value),
            },
            declarator_item,
        ))
    }

    /// Returns the assigned local identifier reference if `item` is an
    /// assignment or update of an assignable local variable without blocking
    /// comments.
    fn assignable_reference(&self, ast: &Ast<'_>, item: Expr) -> Option<IdentifierReference> {
        let target = match ast.expr_data(skip_parentheses(ast, item)) {
            ExprData::AssignmentExpression(assignment) => {
                let AssignmentTargetData::SimpleAssignmentTarget(target) =
                    ast.assignment_target_data(assignment.left(ast))
                else {
                    return None;
                };
                target
            }
            // The value of an item that is not the last one is unused, so
            // `a++` moves as `++a`, whose value is what a later read sees.
            ExprData::UpdateExpression(update) => update.argument(ast),
            _ => return None,
        };
        let SimpleAssignmentTargetData::IdentifierReference(reference) =
            ast.simple_assignment_target_data(target)
        else {
            return None;
        };
        let span = ast.span(item.node_id());
        if !self
            .candidates
            .flags
            .is_collapse_assignable(reference.node_id())
            || has_comments(ast, span, span.start)
        {
            return None;
        }
        Some(reference)
    }

    /// Lightweight check for whether `item` is an assignment to a local
    /// variable that a later read can take, without walking `item` for
    /// suspension or nesting depth.
    #[inline]
    fn is_pending_assignment(&self, ast: &Ast<'_>, item: Expr) -> bool {
        self.assignable_reference(ast, item).is_some()
    }

    /// The assignment to a local variable that a later read can take.
    fn pending_assignment(&self, ast: &Ast<'_>, item: Expr) -> Option<Search> {
        let reference = self.assignable_reference(ast, item)?;
        Some(Search {
            target: Some(Target::Name(reference.name(ast))),
            value: item,
            strict: true,
            callee: true,
            suspends: self.expr_suspends(ast, item),
        })
    }

    /// Moves assignments into later reads of the items of a sequence, and
    /// returns the expression that replaces `node` if an item moved.
    /// `context` is how the value of the sequence is used.
    pub(super) fn collapse_sequence(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        context: Context,
    ) -> Option<Expr> {
        if !self.candidates.flags.has_collapse_assignable() {
            return None;
        }
        let ExprData::SequenceExpression(sequence) = ast.expr_data(node) else {
            return None;
        };
        let expressions = sequence.expressions(ast);
        let count = expressions.len();
        // Most sequences have no assignment to move.
        if !expressions
            .iter()
            .take(count - 1)
            .any(|id| self.is_pending_assignment(ast, ast.get_node_in_sub_range(id)))
        {
            return None;
        }
        // Moved values can contain sequences, so taking the scratch buffer
        // keeps re-entrant calls isolated while reusing capacity otherwise.
        let mut buffers = std::mem::take(&mut self.collapse_seq_buffers);
        buffers.clear();
        let mut changed = false;
        let flags = context.flags();
        let unused = flags & UNUSED != 0;
        let last_flags = if unused {
            TRUTHY | UNUSED
        } else if flags & TRUTHY != 0 {
            TRUTHY
        } else {
            0
        };
        for (index, id) in expressions.iter().enumerate() {
            let mut item = ast.get_node_in_sub_range(id);
            let is_last = index + 1 == count;
            let item_flags = if unused || !is_last {
                TRUTHY | UNUSED
            } else {
                last_flags
            };
            let (collapsed, known_clean) = self.collapse_into(ast, &mut buffers, item, item_flags);
            if let Some(collapsed) = collapsed {
                changed = true;
                item = collapsed;
            }
            let pending = if is_last {
                None
            } else {
                self.pending_item(ast, &buffers, item, known_clean)
            };
            buffers.push(ast, Item::Expr(item), 0, pending);
        }
        let result = if changed {
            buffers
                .kept
                .extend(buffers.items.iter().filter_map(|item| match item {
                    Some(Item::Expr(expr)) => Some(*expr),
                    _ => None,
                }));
            Some(statements::sequence(ast, &buffers.kept))
        } else {
            None
        };
        self.collapse_seq_buffers = buffers;
        result
    }

    /// Whether `expr` has no effects that a moved value can observe or
    /// change, for a value that `suspends` its function or not. Nothing is
    /// replaced.
    fn is_clean(&mut self, ast: &mut Ast<'_>, expr: Expr, suspends: bool) -> bool {
        let search = Search {
            target: None,
            value: expr,
            strict: true,
            callee: true,
            suspends,
        };
        self.walk(ast, &search, expr, 0) == Walk::Clean
    }

    #[inline]
    fn expr_suspends(&self, ast: &Ast<'_>, expr: Expr) -> bool {
        self.can_suspend() && suspends(ast, expr)
    }

    /// Evaluates `expr` in order in search of the read, and replaces the
    /// read if every expression that runs before it allows the move.
    /// Expressions that may not run are not searched. Ancestors of a
    /// replaced read are compressed again, as the traversal would compress
    /// them with the new child.
    ///
    /// `flags` describe how the value of `expr` is used, so the compressed
    /// ancestors and the moved value use the context that the traversal
    /// would have given them.
    fn walk(&mut self, ast: &mut Ast<'_>, search: &Search, expr: Expr, flags: Flags) -> Walk {
        // A walk for several reads goes on after a replaced read, and
        // compresses `expr` again once.
        let mut found = false;
        self.collapse_depth += 1;
        let mut walk = self.walk_expr(ast, search, expr, flags, &mut found);
        if found {
            walk = Walk::Found(self.recompress(ast, expr, flags));
        }
        self.collapse_depth -= 1;
        walk
    }

    /// Walks `expr` for `walk`. A walk for several reads sets `found` when it
    /// replaced a read in a child of `expr`.
    fn walk_expr(
        &mut self,
        ast: &mut Ast<'_>,
        search: &Search,
        expr: Expr,
        flags: Flags,
        found: &mut bool,
    ) -> Walk {
        if let Some(value) = self.found(ast, search, expr) {
            prefix_update(ast, search, value);
            let value = self.move_unnamed(ast, value, flags);
            return Walk::Found(Some(self.compress_moved(ast, value, flags)));
        }
        let several = matches!(search.target, Some(Target::Pure));
        // Walks a child that always runs, and applies its replacement.
        macro_rules! visit {
            ($child:expr, $new:ident => $apply:expr) => {
                visit!(@walk, $child, 0, $new => $apply);
            };
            ($child:expr, $child_flags:expr, $new:ident => $apply:expr) => {
                visit!(@walk, $child, $child_flags, $new => $apply);
            };
            // An optional call callee or template tag, where a replaced
            // member or dynamic reference becomes `(0, value)`.
            (callee $child:expr, $new:ident => $apply:expr) => {
                visit!(@walk_callee, $child, REFERENCE_POSITION | KEPT_MEMBER, $new => $apply);
            };
            // A non-optional call callee, where bare `eval` also becomes
            // `(0, eval)` so the call stays indirect.
            (call_callee $child:expr, $new:ident => $apply:expr) => {
                visit!(@walk_call_callee, $child, REFERENCE_POSITION | KEPT_MEMBER, $new => $apply);
            };
            (@$method:ident, $child:expr, $child_flags:expr, $new:ident => $apply:expr) => {
                let child = $child;
                match self.$method(ast, search, child, $child_flags) {
                    Walk::Found(replacement) => {
                        if let Some($new) = replacement {
                            $apply;
                        }
                        if !several {
                            return Walk::Found(self.recompress(ast, expr, flags));
                        }
                        *found = true;
                    }
                    // A value without effects moves past effects.
                    Walk::Clean => {}
                    Walk::Dirty if !search.strict => {}
                    Walk::Refused => return Walk::Refused,
                    _ => return Walk::Fail,
                }
            };
        }
        // An effect before later children.
        macro_rules! effect {
            () => {
                if search.strict {
                    return Walk::Fail;
                }
            };
        }
        // A child that may not run. It is not searched.
        macro_rules! maybe {
            ($child:expr) => {
                if search.strict && !self.is_clean(ast, $child, search.suspends) {
                    return Walk::Fail;
                }
            };
        }
        // Call arguments, which run in order.
        macro_rules! arguments {
            ($arguments:expr) => {
                let arguments = $arguments;
                for id in arguments.iter() {
                    match ast.argument_data(ast.get_node_in_sub_range(id)) {
                        ArgumentData::Expr(argument) => {
                            visit!(argument, new => arguments.replace_slot(ast, id, Argument::Expr(new)));
                        }
                        // Spread runs the iterator protocol.
                        ArgumentData::SpreadElement(spread) => {
                            visit!(spread.argument(ast), new => spread.set_argument(ast, new));
                            effect!();
                        }
                    }
                }
            };
        }
        match ast.expr_data(expr) {
            ExprData::IdentifierReference(_) => {
                return if self
                    .candidates
                    .flags
                    .is_collapse_stable_or_captured(expr.node_id(), search.suspends)
                {
                    Walk::Clean
                } else {
                    Walk::Dirty
                };
            }
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::MetaProperty(_)
            | ExprData::Function(_)
            | ExprData::ArrowFunctionExpression(_) => return Walk::Clean,
            ExprData::ParenthesizedExpression(parenthesized) => {
                let inner = parenthesized.expression(ast);
                visit!(inner, flags, new => parenthesized.set_expression(ast, new));
            }
            ExprData::SequenceExpression(sequence) => {
                let expressions = sequence.expressions(ast);
                let count = expressions.len();
                let unused = flags & UNUSED != 0;
                let last_flags = if unused {
                    TRUTHY | UNUSED
                } else if flags & TRUTHY != 0 {
                    TRUTHY
                } else {
                    0
                };
                for (index, id) in expressions.iter().enumerate() {
                    let item = ast.get_node_in_sub_range(id);
                    let item_flags = if unused || index + 1 < count {
                        TRUTHY | UNUSED
                    } else {
                        last_flags
                    };
                    visit!(item, item_flags, new => expressions.replace_slot(ast, id, new));
                }
            }
            ExprData::UnaryExpression(unary) => match unary.operator(ast) {
                UnaryOperator::Delete => return Walk::Dirty,
                UnaryOperator::Typeof => {
                    // `typeof` does not throw for an undeclared name, which
                    // the value would read.
                    if self.refuses(ast, search, unary.argument(ast), |value| {
                        matches!(
                            ast.expr_data(skip_parentheses(ast, value.value)),
                            ExprData::IdentifierReference(_)
                        )
                    }) {
                        return Walk::Refused;
                    }
                    visit!(unary.argument(ast), REFERENCE_POSITION | TYPEOF_MEMBER, new => unary.set_argument(ast, new));
                }
                UnaryOperator::Void => {
                    visit!(unary.argument(ast), new => unary.set_argument(ast, new));
                }
                UnaryOperator::LogicalNot => {
                    visit!(unary.argument(ast), TRUTHY | NEGATED, new => unary.set_argument(ast, new));
                }
                // Numeric conversion can call `valueOf`.
                UnaryOperator::Negate | UnaryOperator::Positive | UnaryOperator::BitwiseNot => {
                    visit!(unary.argument(ast), new => unary.set_argument(ast, new));
                    if Value::of(ast, expr).is_none() {
                        return Walk::Dirty;
                    }
                }
            },
            ExprData::BinaryExpression(binary) => {
                visit!(binary.left(ast), new => binary.set_left(ast, new));
                visit!(binary.right(ast), new => binary.set_right(ast, new));
                // Other operators convert their operands.
                if !matches!(
                    binary.operator(ast),
                    BinaryOperator::StrictEqual | BinaryOperator::StrictNotEqual
                ) && Value::of(ast, expr).is_none()
                {
                    return Walk::Dirty;
                }
            }
            ExprData::LogicalExpression(logical) => {
                let left_flags = if flags & TRUTHY != 0 {
                    match logical.operator(ast) {
                        LogicalOperator::Or => TRUTHY,
                        LogicalOperator::And => TRUTHY | AND_OPERAND,
                        LogicalOperator::NullishCoalescing => AND_OPERAND,
                    }
                } else {
                    0
                };
                visit!(logical.left(ast), left_flags, new => logical.set_left(ast, new));
                maybe!(logical.right(ast));
            }
            ExprData::ConditionalExpression(conditional) => {
                visit!(conditional.test(ast), TRUTHY, new => conditional.set_test(ast, new));
                maybe!(conditional.consequent(ast));
                maybe!(conditional.alternate(ast));
            }
            ExprData::AssignmentExpression(assignment) => {
                let AssignmentTargetData::SimpleAssignmentTarget(target) =
                    ast.assignment_target_data(assignment.left(ast))
                else {
                    return Walk::Dirty;
                };
                let compound = assignment.operator(ast) != AssignmentOperator::Assign;
                let mut right_flags = 0;
                match ast.simple_assignment_target_data(target) {
                    // A compound assignment reads the target first.
                    SimpleAssignmentTargetData::IdentifierReference(_) => {
                        if compound {
                            effect!();
                        } else {
                            right_flags = NAMING_POSITION;
                        }
                    }
                    SimpleAssignmentTargetData::MemberExpression(member) => {
                        // Like terser, `a = b; a.c = d` keeps its form.
                        if self.refuses(ast, search, member.object(ast), |value| {
                            assigns_identifier(ast, value.value)
                        }) {
                            return Walk::Fail;
                        }
                        visit!(member.object(ast), new => member.set_object(ast, new));
                        if member.computed(ast)
                            && let PropertyKeyData::Expr(key) =
                                ast.property_key_data(member.property(ast))
                        {
                            visit!(key, new => {
                                member.set_property(ast, PropertyKey::Expr(new));
                                if self.options.properties {
                                    super::properties::member(ast, member);
                                }
                            });
                        }
                        if compound {
                            effect!();
                        }
                    }
                    _ => return Walk::Dirty,
                }
                // The right side of a logical assignment may not run.
                if matches!(
                    assignment.operator(ast),
                    AssignmentOperator::LogicalOrAssign
                        | AssignmentOperator::LogicalAndAssign
                        | AssignmentOperator::NullishAssign
                ) {
                    maybe!(assignment.right(ast));
                } else {
                    visit!(assignment.right(ast), right_flags, new => assignment.set_right(ast, new));
                }
                return Walk::Dirty;
            }
            ExprData::MemberExpression(member) => {
                // An optional link is in a chain, which is walked separately.
                if member.optional(ast) {
                    return Walk::Dirty;
                }
                visit!(member.object(ast), new => member.set_object(ast, new));
                if member.computed(ast)
                    && let PropertyKeyData::Expr(key) = ast.property_key_data(member.property(ast))
                {
                    visit!(key, new => member.set_property(ast, PropertyKey::Expr(new)));
                }
                // A static property of a standard global object, such as
                // `Object.assign`, is data.
                if !member.computed(ast)
                    && self
                        .candidates
                        .collapse
                        .namespaces
                        .contains(skip_parentheses(ast, member.object(ast)).node_id())
                {
                    return Walk::Clean;
                }
                // A getter can run.
                return Walk::Dirty;
            }
            ExprData::CallExpression(call) => {
                if call.optional(ast) {
                    return Walk::Dirty;
                }
                let callee = call.callee(ast);
                // A `super` call evaluates its arguments first.
                if !matches!(ast.expr_data(callee), ExprData::Super(_)) {
                    visit!(call_callee callee, new => call.set_callee(ast, new));
                }
                arguments!(call.arguments(ast));
                return Walk::Dirty;
            }
            ExprData::NewExpression(new_expression) => {
                visit!(new_expression.callee(ast), new => new_expression.set_callee(ast, new));
                arguments!(new_expression.arguments(ast));
                return Walk::Dirty;
            }
            ExprData::ChainExpression(chain) => {
                // The parts before the first optional link always run.
                let mut node = chain.expression(ast);
                let mut head = None;
                loop {
                    match ast.expr_data(node) {
                        ExprData::MemberExpression(member) => {
                            if member.optional(ast) {
                                head = Some(node);
                            }
                            node = member.object(ast);
                        }
                        ExprData::CallExpression(call) => {
                            if call.optional(ast) {
                                head = Some(node);
                            }
                            node = call.callee(ast);
                        }
                        _ => break,
                    }
                }
                match head.map(|head| ast.expr_data(head)) {
                    Some(ExprData::MemberExpression(member)) => {
                        visit!(member.object(ast), new => member.set_object(ast, new));
                    }
                    Some(ExprData::CallExpression(call)) => {
                        let callee = call.callee(ast);
                        visit!(callee callee, new => call.set_callee(ast, new));
                    }
                    _ => {}
                }
                return Walk::Dirty;
            }
            ExprData::TaggedTemplateExpression(tagged) => {
                let tag = tagged.tag(ast);
                visit!(callee tag, new => tagged.set_tag(ast, new));
                let expressions = tagged.quasi(ast).expressions(ast);
                for id in expressions.iter() {
                    let item = ast.get_node_in_sub_range(id);
                    visit!(item, new => expressions.replace_slot(ast, id, new));
                }
                return Walk::Dirty;
            }
            ExprData::TemplateLiteral(template) => {
                let expressions = template.expressions(ast);
                for id in expressions.iter() {
                    let item = ast.get_node_in_sub_range(id);
                    visit!(item, new => expressions.replace_slot(ast, id, new));
                    // `ToString` can call user code.
                    if Value::of(ast, ast.get_node_in_sub_range(id)).is_none() {
                        effect!();
                    }
                }
            }
            ExprData::ArrayExpression(array) => {
                let elements = array.elements(ast);
                for id in elements.iter() {
                    let Some(element) = ast.get_node_in_sub_range(id) else {
                        continue;
                    };
                    match ast.argument_data(element) {
                        ArgumentData::Expr(element) => {
                            visit!(element, new => elements.replace_slot(ast, id, Some(Argument::Expr(new))));
                        }
                        ArgumentData::SpreadElement(spread) => {
                            visit!(spread.argument(ast), new => spread.set_argument(ast, new));
                            effect!();
                        }
                    }
                }
            }
            ExprData::ObjectExpression(object) => {
                for id in object.properties(ast).iter() {
                    match ast.object_property_kind_data(ast.get_node_in_sub_range(id)) {
                        ObjectPropertyKindData::ObjectProperty(property) => {
                            if let PropertyKeyData::Expr(key) =
                                ast.property_key_data(property.key(ast))
                            {
                                visit!(key, new => {
                                    property.set_key(ast, PropertyKey::Expr(new));
                                    if self.options.properties {
                                        super::properties::object_property(ast, property);
                                    }
                                    super::update_shorthand(
                                        ast,
                                        property,
                                        self.options.target >= 2015,
                                    );
                                });
                                // `ToPropertyKey` can call user code.
                                if property.computed(ast)
                                    && matches!(
                                        ast.property_key_data(property.key(ast)),
                                        PropertyKeyData::Expr(key) if Value::of(ast, key).is_none()
                                    )
                                {
                                    effect!();
                                }
                            }
                            visit!(property.value(ast), NAMING_POSITION, new => {
                                property.set_value(ast, new);
                                super::update_shorthand(
                                    ast,
                                    property,
                                    self.options.target >= 2015,
                                );
                            });
                        }
                        // Spread runs getters.
                        ObjectPropertyKindData::SpreadElement(spread) => {
                            visit!(spread.argument(ast), new => spread.set_argument(ast, new));
                            effect!();
                        }
                    }
                }
            }
            ExprData::AwaitExpression(await_expression) => {
                visit!(await_expression.argument(ast), new => await_expression.set_argument(ast, new));
                return Walk::Dirty;
            }
            ExprData::YieldExpression(yield_expression) => {
                if let Some(argument) = yield_expression.argument(ast) {
                    visit!(argument, new => yield_expression.set_argument(ast, Some(new)));
                }
                return Walk::Dirty;
            }
            _ => return Walk::Dirty,
        }
        Walk::Clean
    }

    /// The value that replaces `expr` if it is a read that `search` finds.
    /// A walk for several reads finds each read once. A value that would
    /// nest more than `MAX_DEPTH` expressions deep at the read stays, so
    /// that a long chain of moves does not nest too deeply for a parser.
    fn found(&mut self, ast: &Ast<'_>, search: &Search, expr: Expr) -> Option<Expr> {
        self.found_with(ast, search, expr, |_| ())
            .map(|(value, _)| value)
    }

    /// Like `found`, also returning `extra(matched)` for the matched `Search`.
    fn found_with<T>(
        &mut self,
        ast: &Ast<'_>,
        search: &Search,
        expr: Expr,
        extra: impl FnOnce(&Search) -> T,
    ) -> Option<(Expr, T)> {
        let depth = self.collapse_depth;
        match search.target {
            None => None,
            Some(Target::Read(node)) => {
                if expr.node_id() != node
                    || !matches!(ast.expr_data(expr), ExprData::IdentifierReference(_))
                    || !fits_nesting(ast, search.value, depth)
                {
                    return None;
                }
                Some((search.value, extra(search)))
            }
            Some(Target::Name(name)) => {
                let ExprData::IdentifierReference(reference) = ast.expr_data(expr) else {
                    return None;
                };
                let ref_name = reference.name(ast);
                if ref_name.len() != name.len()
                    || ast.get_utf8(ref_name) != ast.get_utf8(name)
                    || !fits_nesting(ast, search.value, depth)
                {
                    return None;
                }
                Some((search.value, extra(search)))
            }
            Some(Target::Pure) => {
                if !matches!(ast.expr_data(expr), ExprData::IdentifierReference(_)) {
                    return None;
                }
                let pure = &mut self.collapse_pure;
                if !pure
                    .reads
                    .get(&expr.node_id())
                    .is_some_and(|(value, _)| fits_nesting(ast, value.value, depth))
                {
                    return None;
                }
                let (value, idx) = pure.reads.remove(&expr.node_id())?;
                pure.moved.push(idx);
                Some((value.value, extra(&value)))
            }
        }
    }

    /// Whether `expr`, which can be in parentheses, is a read that `search`
    /// finds and whose value `refuse` keeps out of its position. A walk for
    /// several reads keeps that read and goes on.
    fn refuses(
        &mut self,
        ast: &Ast<'_>,
        search: &Search,
        expr: Expr,
        refuse: impl Fn(&Search) -> bool,
    ) -> bool {
        if search.target.is_none() {
            return false;
        }
        let expr = skip_parentheses(ast, expr);
        if !matches!(search.target, Some(Target::Pure)) {
            return search.matches(ast, expr) && refuse(search);
        }
        let pure = &mut self.collapse_pure.reads;
        if pure
            .get(&expr.node_id())
            .is_some_and(|(value, _)| refuse(value))
        {
            pure.remove(&expr.node_id());
        }
        false
    }

    fn walk_callee(
        &mut self,
        ast: &mut Ast<'_>,
        search: &Search,
        expr: Expr,
        flags: Flags,
    ) -> Walk {
        self.walk_callee_expr(ast, search, expr, flags, false)
    }

    fn walk_call_callee(
        &mut self,
        ast: &mut Ast<'_>,
        search: &Search,
        expr: Expr,
        flags: Flags,
    ) -> Walk {
        self.walk_callee_expr(ast, search, expr, flags, true)
    }

    /// Walks a callee or tag, wrapping a replaced read in `(0, value)` when
    /// placing `value` directly there would pass a receiver or, with
    /// `direct_eval`, turn an alias call into a direct `eval`.
    fn walk_callee_expr(
        &mut self,
        ast: &mut Ast<'_>,
        search: &Search,
        expr: Expr,
        flags: Flags,
        direct_eval: bool,
    ) -> Walk {
        let inner = skip_parentheses(ast, expr);
        self.collapse_depth += 1;
        let matched = self.found_with(ast, search, inner, |value| {
            !value.callee
                || (direct_eval && crate::dynamic::eval_reference(ast, value.value).is_some())
        });
        self.collapse_depth -= 1;
        if let Some((value, detach)) = matched {
            prefix_update(ast, search, value);
            let value = self.move_unnamed(ast, value, flags);
            let value = self.compress_moved(ast, value, flags);
            let replacement = if detach {
                super::unbound_value(ast, ast.span(inner.node_id()), value)
            } else {
                value
            };
            return Walk::Found(Some(replacement));
        }
        self.walk(ast, search, expr, flags)
    }

    /// Compresses a value that moved to a position with `flags` again, with
    /// the operands whose context changed, as the traversal would have
    /// compressed it there. Moved values come from positions whose value is
    /// used, so only the operands that the new context reaches change.
    pub(super) fn compress_moved(&mut self, ast: &mut Ast<'_>, expr: Expr, flags: Flags) -> Expr {
        if Context::at(ast, expr, flags).flags() == 0 {
            return expr;
        }
        let operand = |this: &mut Self, ast: &mut Ast<'_>, child: Expr| {
            let child_flags = booleans::child_flags(ast, expr, flags, child);
            if child_flags == booleans::child_flags(ast, expr, 0, child) {
                return None;
            }
            let new = this.compress_moved(ast, child, child_flags);
            (new != child).then_some(new)
        };
        match ast.expr_data(expr) {
            ExprData::ConditionalExpression(conditional) => {
                if let Some(new) = operand(self, ast, conditional.consequent(ast)) {
                    conditional.set_consequent(ast, new);
                }
                if let Some(new) = operand(self, ast, conditional.alternate(ast)) {
                    conditional.set_alternate(ast, new);
                }
            }
            ExprData::LogicalExpression(logical) => {
                if let Some(new) = operand(self, ast, logical.left(ast)) {
                    logical.set_left(ast, new);
                }
                if let Some(new) = operand(self, ast, logical.right(ast)) {
                    logical.set_right(ast, new);
                }
            }
            ExprData::SequenceExpression(sequence) => {
                let expressions = sequence.expressions(ast);
                if let Some(id) = expressions.iter().next_back()
                    && let Some(new) = operand(self, ast, ast.get_node_in_sub_range(id))
                {
                    expressions.replace_slot(ast, id, new);
                }
            }
            // The operand of `!` has the same context everywhere.
            _ => {}
        }
        let context = Context::at(ast, expr, flags);
        self.compress_expr(ast, expr, context, flags)
            .unwrap_or(expr)
    }

    /// Compresses an expression whose child was replaced, as its exit hooks
    /// would. Returns the expression that replaces it, if any.
    pub(super) fn recompress(
        &mut self,
        ast: &mut Ast<'_>,
        expr: Expr,
        flags: Flags,
    ) -> Option<Expr> {
        let data = ast.expr_data(expr);
        match data {
            ExprData::BinaryExpression(binary) => self.compress_binary(ast, binary),
            ExprData::MemberExpression(member) if self.options.properties => {
                super::properties::member(ast, member);
            }
            _ => {}
        }
        let context = if matches!(
            data,
            ExprData::CallExpression(_) | ExprData::MemberExpression(_)
        ) {
            Context::from_flags(flags)
        } else {
            Context::at(ast, expr, flags)
        };
        let replacement = self.compress_expr(ast, expr, context, flags)?;
        Some(self.keep_unnamed(ast, data, replacement, flags))
    }
}

/// Turns a moved pending `a++` into `++a`: the read it replaces sees the
/// updated value. Only a pending assignment (`Target::Name`) is an item whose
/// own value is unused; a moved initializer or assigned value keeps its
/// update as written, because its value is what the read sees.
fn prefix_update(ast: &mut Ast<'_>, search: &Search, value: Expr) {
    if matches!(search.target, Some(Target::Name(_)))
        && let ExprData::UpdateExpression(update) = ast.expr_data(skip_parentheses(ast, value))
    {
        update.set_prefix(ast, true);
    }
}

/// Whether a statement can hold a value that its later items read: a
/// declaration of more than one name, or a block that the list merges.
fn has_items(ast: &Ast<'_>, statement: Stmt, blocks: bool) -> bool {
    match ast.stmt_data(statement) {
        StmtData::Declaration(declaration) => matches!(ast.decl_data(declaration),
            DeclData::VariableDeclaration(declaration) if declaration.declarators(ast).len() > 1),
        StmtData::BlockStatement(_) => blocks,
        _ => false,
    }
}

/// Whether the left side of a `for`-`in` or `for`-`of` loop is evaluated in
/// the scope of the statement list: an assignment target, or a `var`
/// declaration without initializer.
fn is_plain_loop_left(ast: &Ast<'_>, left: ForStatementLeftData) -> bool {
    match left {
        ForStatementLeftData::AssignmentTarget(_) => true,
        ForStatementLeftData::VariableDeclaration(declaration) => {
            declaration.kind(ast) == VariableKind::Var
                && declaration
                    .declarators(ast)
                    .iter()
                    .all(|id| ast.get_node_in_sub_range(id).init(ast).is_none())
        }
    }
}

/// Whether `expr` assigns the value of an identifier.
fn assigns_identifier(ast: &Ast<'_>, expr: Expr) -> bool {
    matches!(ast.expr_data(skip_parentheses(ast, expr)), ExprData::AssignmentExpression(assignment)
    if matches!(
        ast.expr_data(skip_parentheses(ast, assignment.right(ast))),
        ExprData::IdentifierReference(_)
    ))
}

/// Whether `expr` is a member reference, which a call would use as `this`.
fn is_member(ast: &Ast<'_>, expr: Expr) -> bool {
    match ast.expr_data(skip_parentheses(ast, expr)) {
        ExprData::MemberExpression(_) => true,
        ExprData::ChainExpression(chain) => matches!(
            ast.expr_data(skip_parentheses(ast, chain.expression(ast))),
            ExprData::MemberExpression(_)
        ),
        _ => false,
    }
}

/// The most expressions that may enclose a moved value and the expressions
/// in it, counted from a statement, so that a long chain of moves, as in
/// `var b = f(a), c = f(b), ...`, does not become expressions nested too
/// deeply for a parser. The chain goes on from the value that stays.
const MAX_DEPTH: u32 = 256;

/// Whether placing `expr` at nesting depth `depth` stays within `MAX_DEPTH`
/// nested expressions outside nested functions and classes.
fn fits_nesting(ast: &Ast<'_>, expr: Expr, depth: u32) -> bool {
    if depth >= MAX_DEPTH {
        return false;
    }
    if matches!(
        ast.expr_data(expr),
        ExprData::IdentifierReference(_)
            | ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::ThisExpression(_)
            | ExprData::Super(_)
            | ExprData::MetaProperty(_)
            | ExprData::Function(_)
            | ExprData::ArrowFunctionExpression(_)
            | ExprData::Class(_)
    ) {
        return true;
    }
    let mut counter = Nesting {
        ast,
        depth: 0,
        limit: MAX_DEPTH - depth,
        exceeded: false,
    };
    counter.visit_expr(expr);
    !counter.exceeded
}

struct Nesting<'a, 'b> {
    ast: &'b Ast<'a>,
    depth: u32,
    limit: u32,
    exceeded: bool,
}

impl<'a> Visit<'a> for Nesting<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn visit_expr(&mut self, node: Expr) {
        if self.exceeded {
            return;
        }
        self.depth += 1;
        if self.depth > self.limit {
            self.exceeded = true;
        } else {
            node.visit_children_with(self);
        }
        self.depth -= 1;
    }

    fn visit_function(&mut self, _node: Function) {}

    fn visit_arrow_function_expression(&mut self, _node: ArrowFunctionExpression) {}

    fn visit_class(&mut self, _node: Class) {}
}

/// Whether `expr` has an `await` or a `yield` outside nested functions.
fn suspends(ast: &Ast<'_>, expr: Expr) -> bool {
    let mut finder = Suspends { ast, found: false };
    expr.visit_with(&mut finder);
    finder.found
}

struct Suspends<'a, 'b> {
    ast: &'b Ast<'a>,
    found: bool,
}

impl<'a> Visit<'a> for Suspends<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn visit_expr(&mut self, node: Expr) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    fn visit_function(&mut self, _node: Function) {}

    fn visit_arrow_function_expression(&mut self, _node: ArrowFunctionExpression) {}

    fn visit_await_expression(&mut self, _node: AwaitExpression) {
        self.found = true;
    }

    fn visit_yield_expression(&mut self, _node: YieldExpression) {
        self.found = true;
    }
}

/// Appends the first `count` statements of `list` to `out`, flattening merged
/// blocks the same way `flatten_from` does.
fn flatten_prefix(
    ast: &Ast<'_>,
    list: SubRange<Stmt>,
    count: usize,
    blocks: bool,
    out: &mut Vec<Stmt>,
) {
    for id in list.iter().take(count) {
        let statement = ast.get_node_in_sub_range(id);
        match ast.stmt_data(statement) {
            StmtData::BlockStatement(block)
                if blocks && !statements::declares_lexical(ast, block) =>
            {
                let body = block.body(ast);
                flatten_prefix(ast, body, body.len(), blocks, out);
            }
            _ => out.push(statement),
        }
    }
}

/// Applies the moves of a scan to the declarations and expression statements
/// that held the moved values, and returns the list without removed
/// statements.
fn rebuild(
    ast: &mut Ast<'_>,
    list: SubRange<Stmt>,
    prefix_end: usize,
    blocks: bool,
    buffers: &mut Buffers,
) -> SubRange<Stmt> {
    let mut start = 0;
    while start < buffers.items.len() {
        let owner = buffers.owners[start];
        let mut end = start;
        while end < buffers.items.len() && buffers.owners[end] == owner {
            end += 1;
        }
        let items = &buffers.items[start..end];
        if items.iter().any(Option::is_none)
            && let Some(statement) = buffers.statements[owner]
        {
            let kept = items.iter().flatten().copied();
            match ast.stmt_data(statement) {
                StmtData::Declaration(declaration) => {
                    let DeclData::VariableDeclaration(declaration) = ast.decl_data(declaration)
                    else {
                        unreachable!();
                    };
                    let declarators: Vec<_> = kept
                        .map(|item| match item {
                            Item::Declarator(declarator) => declarator,
                            Item::Expr(_) => unreachable!(),
                        })
                        .collect();
                    // Records of hoisted names read the declarators.
                    let range = ast.add_sub_range(declarators.iter().copied());
                    declaration.set_declarators(ast, range);
                    if declarators.is_empty() {
                        buffers.statements[owner] = None;
                    }
                }
                StmtData::ExpressionStatement(expression_statement) => {
                    let expressions: Vec<_> = kept
                        .map(|item| match item {
                            Item::Expr(expr) => expr,
                            Item::Declarator(_) => unreachable!(),
                        })
                        .collect();
                    if expressions.is_empty() {
                        buffers.statements[owner] = None;
                    } else {
                        let expression = statements::sequence(ast, &expressions);
                        expression_statement.set_expression(ast, expression);
                    }
                }
                _ => unreachable!(),
            }
        }
        start = end;
    }
    if prefix_end == 0 {
        ast.add_sub_range(buffers.statements.iter().flatten().copied())
    } else {
        let mut out = Vec::with_capacity(prefix_end + buffers.statements.len());
        flatten_prefix(ast, list, prefix_end, blocks, &mut out);
        out.extend(buffers.statements.iter().flatten().copied());
        ast.add_sub_range(out)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::minify_stable;
    use crate::{CompressOptions, MinifierOptions};

    #[test]
    fn collapse_detached_callees() {
        let no_mangle = MinifierOptions {
            mangle: None,
            ..MinifierOptions::default()
        };

        let output = minify_stable("function f(x){const a=x.execute;return a()}", &no_mangle);
        assert_eq!(output, "function f(x){return(0,x.execute)()}");

        let output = minify_stable("function f(x){const a=x.execute;return a?.()}", &no_mangle);
        assert_eq!(output, "function f(x){return(0,x.execute)?.()}");

        let output = minify_stable("function f(x){const a=x.execute;return a`hi`}", &no_mangle);
        assert_eq!(output, "function f(x){return(0,x.execute)`hi`}");

        let output = minify_stable("function f(){const e=eval;return e(\"1\")}", &no_mangle);
        assert_eq!(output, "function f(){return(0,eval)(\"1\")}");

        let output = minify_stable("function f(x){const a=x?.execute;return a?.()}", &no_mangle);
        assert_eq!(output, "function f(x){return(0,x?.execute)?.()}");

        let output = minify_stable("function f(x){const a=x?.execute;return a()}", &no_mangle);
        assert_eq!(output, "function f(x){return(0,x?.execute)()}");

        let output = minify_stable("function f(fn){const a=fn;return a()}", &no_mangle);
        assert_eq!(output, "function f(fn){return fn()}");

        let output = minify_stable(
            "function f(x){const a=x.execute;g();return a()}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x){let a=x.execute;return g(),a()}");
    }

    #[test]
    fn collapse_updates() {
        let no_mangle = MinifierOptions {
            mangle: None,
            ..MinifierOptions::default()
        };

        let output = minify_stable("function f(a){var c=a.x;c++;return c>5}", &no_mangle);
        assert_eq!(output, "function f(a){var c=a.x;return++c>5}");

        let output = minify_stable("function f(a){var c=a.x;c--;return[c,c]}", &no_mangle);
        assert_eq!(output, "function f(a){var c=a.x;return[--c,c]}");

        let output = minify_stable("function f(a){var c=a.x;c++;c++;return c}", &no_mangle);
        assert_eq!(output, "function f(a){var c=a.x;return c++,++c}");

        let output = minify_stable(
            "function f(s){for(var n=0;;){n++;if(n===s.t)break;g()}}",
            &no_mangle,
        );
        assert_eq!(output, "function f(s){for(var n=0;++n!==s.t;)g()}");

        let output = minify_stable("function f(a){var b=a++;return[b,a]}", &no_mangle);
        assert_eq!(output, "function f(a){return[a++,a]}");

        let output = minify_stable("function f(s,x){var i=s.n++;s[i]=x}", &no_mangle);
        assert_eq!(output, "function f(s,x){s[s.n++]=x}");
    }

    #[test]
    fn collapse_factored_assignments() {
        let no_mangle = MinifierOptions {
            mangle: None,
            ..MinifierOptions::default()
        };
        let keep_unused = MinifierOptions {
            compress: Some(CompressOptions {
                unused: false,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let keep_fn_names = MinifierOptions {
            compress: Some(CompressOptions {
                keep_fn_names: true,
                ..CompressOptions::default()
            }),
            mangle: None,
        };

        let output = minify_stable(
            "function f(x,a,b){var y;if(x)y=a();else y=b();return y}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x,a,b){return x?a():b()}");

        let output = minify_stable(
            "function f(x,a,b){let y;if(x)y=a();else y=b();return y}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x,a,b){return x?a():b()}");

        let output = minify_stable(
            "function f(x,z,a,b,c){var y;if(x)y=a();else if(z)y=b();else y=c();return y}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x,z,a,b,c){return x?a():z?b():c()}");

        let output = minify_stable(
            "function f(x,a,b,c){var z=c(),y;if(x)y=a();else y=b();return y+z}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x,a,b,c){var z=c();return(x?a():b())+z}");

        let output = minify_stable("function f(x,a){var y;if(x)y=a();return y}", &no_mangle);
        assert_eq!(output, "function f(x,a){var y;return x&&(y=a()),y}");

        let output = minify_stable(
            "function f(x,a,b){var y;if(x)y=a();else y=b();use(y);return y}",
            &no_mangle,
        );
        assert_eq!(
            output,
            "function f(x,a,b){var y;return y=x?a():b(),use(y),y}"
        );

        let output = minify_stable(
            "function f(x,a,b){var y;if(x)y=a();else y=b();return()=>y}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x,a,b){var y;return y=x?a():b(),()=>y}");

        let output = minify_stable(
            "function f(x,a,b){var y;if(x)y+=a();else y+=b();return y}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x,a,b){var y;return y+=x?a():b()}");

        let output = minify_stable(
            "function f(x,o,p){var y;if(x)y=o.m;else y=p.m;return y()}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x,o,p){return(x?o.m:p.m)()}");

        let output = minify_stable("function f(o){var y;y=o.m;return y()}", &no_mangle);
        assert_eq!(output, "function f(o){return(0,o.m)()}");

        let output = minify_stable(
            "function f(){var y;y=undeclared;return typeof y}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){var y;return typeof(y=undeclared)}");

        let output = minify_stable(
            "function f(x,a,b){var y;if(x)y=a();else y=b();return y}",
            &keep_unused,
        );
        assert_eq!(output, "function f(x,a,b){var y;return y=x?a():b()}");

        let output = minify_stable("function f(){var y;y=()=>{};return y}", &keep_fn_names);
        assert_eq!(output, "function f(){var y;return y=()=>{}}");
    }
}
