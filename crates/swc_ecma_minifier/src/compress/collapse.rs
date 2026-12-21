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

use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrowFunctionExpression, AssignmentExpression, AssignmentOperator, Ast,
    AstUtf8, AstWtf8, AwaitExpression, BinaryOperator, BlockStatement, CallExpression, Class, Expr,
    ExprData, ForStatementInit, ForStatementInitData, ForStatementLeftData, Function,
    IdentifierReference, LogicalOperator, MemberExpression, NodeId, NodeKind, NodeKindData,
    ObjectPropertyKindData, PropertyKey, PropertyKeyData, ScopeId, SequenceExpression, Stmt,
    SubRange, SymbolId, UnaryOperator, VariableDeclaration, VariableDeclarator, VariableKind,
    Visit, VisitWith, YieldExpression,
};
use swc_next_ecma_semantic::{Declaration, Reference, Semantic, SymbolFlags};

use super::{
    Compressor, ParameterStarts, ScopeInfo, annotations,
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
        BIND_COLLAPSE, BIND_COLLAPSE_PAIR, EXPR_COLLAPSE_ASSIGNABLE, EXPR_COLLAPSE_CAPTURED,
        EXPR_COLLAPSE_STABLE, EXPR_STABLE_BASE, NodeFlags, P_COLLAPSE_CAPTURED, P_COLLAPSE_STABLE,
        P_STABLE_BASE,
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
    /// Aliases whose direct calls may change on recompression.
    pub(super) alias_calls: FxHashMap<NodeId, CalleeAlias>,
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
    /// Reads of unresolved names that the program does not assign, which a
    /// moved value can pass: reads of global variables have no side effects,
    /// as in the SWC v1 minifier assumptions.
    unassigned_globals: IdSet<NodeId>,
    /// Uninitialized local `var`/`let` bindings with one live read and only
    /// plain assignments, tracked across conditional assignment hoisting so
    /// the final assignment and its declarator can drop together.
    pub(super) single_writes: RefCell<SingleWrites>,
}

pub(super) struct CalleeAlias {
    /// A direct call needs a surviving shadow to prevent a second-pass
    /// move. `None` means a binding already guarantees it.
    pub(super) shadows: Option<Vec<NodeId>>,
    pub(super) call: CallExpression,
    pub(super) trim: Option<super::reduce::AliasTrim>,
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

/// The bit of `console` in `Declarations::patched_globals`, set when a
/// program reads it through a property as a value, as in
/// `const logger = globalThis.console`.
pub(super) const CONSOLE_PATCHED: u32 = 1 << 31;

/// Whether `name` is a method of the `console` namespace in the Console
/// Standard.
fn is_console_method(name: &str) -> bool {
    matches!(
        name,
        "assert"
            | "clear"
            | "count"
            | "countReset"
            | "debug"
            | "dir"
            | "dirxml"
            | "error"
            | "group"
            | "groupCollapsed"
            | "groupEnd"
            | "info"
            | "log"
            | "table"
            | "time"
            | "timeEnd"
            | "timeLog"
            | "trace"
            | "warn"
    )
}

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
pub(super) struct Builder<'a> {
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
    /// Reads of unresolved names, with the name, when no `with` statement
    /// or direct `eval` can assign globals.
    unresolved_reads: Vec<(NodeId, &'a str)>,
    /// The unresolved names that the program assigns.
    written_names: FxHashSet<&'a str>,
}

impl<'a> Builder<'a> {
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

    /// Records an unresolved reference for [`Collapse::unassigned_globals`].
    #[inline]
    pub(super) fn record_global(
        &mut self,
        ast: &Ast<'_>,
        dynamic: &DynamicScopes,
        reference: Reference,
        name: &'a str,
    ) {
        if !dynamic.is_empty() {
            return;
        }
        // The operand of `delete a` is neither a read nor a write reference,
        // but it removes `a`.
        if !reference.flags.is_read_only() {
            self.written_names.insert(name);
        } else if ast.node_kind(reference.node) == NodeKind::IdentifierReference {
            self.unresolved_reads.push((reference.node, name));
        }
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
        if !self.unresolved_reads.is_empty() {
            collapse.unassigned_globals.grow_to(node_count);
            // Like the standard namespaces, `console` has data properties
            // unless the program assigns or passes it.
            let mut console_safe = self.pristine_globals && patched_globals & CONSOLE_PATCHED == 0;
            let mut console_reads = Vec::new();
            for (node, name) in self.unresolved_reads {
                if self.written_names.contains(name) {
                    continue;
                }
                collapse.unassigned_globals.insert(node);
                if console_safe && name == "console" {
                    console_safe = safe_global_reads.contains(node);
                    console_reads.push(node);
                }
            }
            if console_safe && !console_reads.is_empty() {
                collapse.namespaces.grow_to(node_count);
                for node in console_reads {
                    collapse.namespaces.insert(node);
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
    target: Target,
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
    fn matches_ident(&self, ast: &Ast<'_>, reference: IdentifierReference) -> bool {
        match self.target {
            Target::Pure => false,
            Target::Read(node) => reference.node_id() == node,
            Target::Name(name) => {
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
    /// Scratch buffer for kept expressions in `collapse_sequence` and `rebuild`.
    kept: Vec<Expr>,
    /// Scratch buffer for rebuilt statement lists when `prefix_end > 0`.
    rebuilt: Vec<Stmt>,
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
        self.rebuilt.clear();
        self.exposed_block = false;
        if !self.uninitialized.is_empty() {
            self.uninitialized.clear();
        }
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
                    Target::Read(read) if !search.strict => {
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
        let has_comments = !ast.comments().is_empty();
        let start = self.first_pending(ast, list, has_comments)?;
        let mut buffers = std::mem::take(&mut self.collapse_buffers);
        buffers.clear();
        buffers.scope_list = scope_list;
        self.flatten_from(ast, list, start, &mut buffers.statements);
        let mut changed = false;
        let stmt_len = buffers.statements.len();
        for index in 0..stmt_len {
            changed |= self.collapse_statement(
                ast,
                &mut buffers,
                index,
                index + 1 == stmt_len,
                has_comments,
            );
        }
        self.collapse_exposed_block |= buffers.exposed_block;
        let list = changed.then(|| rebuild(ast, list, start, self.options.blocks, &mut buffers));
        self.collapse_buffers = buffers;
        // A declaration whose declarators all moved is removed, so the `var`
        // names of the function cannot join it; see `vars::declare`.
        if changed
            && let Some(Some(scope)) = self.var_scopes.last_mut()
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
            let kind_data = ast.kind_data(statement.node_id());
            let (expr, flags) = match kind_data {
                NodeKindData::ExpressionStatement(statement) => {
                    (statement.expression(ast), TRUTHY | UNUSED)
                }
                NodeKindData::IfStatement(statement) => (statement.test(ast), TRUTHY),
                NodeKindData::ReturnStatement(statement) => match statement.argument(ast) {
                    Some(argument) => (argument, 0),
                    None => continue,
                },
                NodeKindData::ThrowStatement(statement) => (statement.argument(ast), 0),
                NodeKindData::SwitchStatement(statement) => (statement.discriminant(ast), 0),
                NodeKindData::ForStatement(statement) => match statement
                    .init(ast)
                    .map(|init| ast.for_statement_init_data(init))
                {
                    Some(ForStatementInitData::Expr(init)) => (init, TRUTHY | UNUSED),
                    _ => continue,
                },
                NodeKindData::ForInStatement(statement) => (statement.right(ast), 0),
                NodeKindData::ForOfStatement(statement) => (statement.right(ast), 0),
                _ => continue,
            };
            if ast.node_kind(expr.node_id()) != NodeKind::SequenceExpression {
                continue;
            }
            let context = Context::at(ast, expr, flags);
            let Some(collapsed) = self.collapse_sequence(ast, expr, context) else {
                continue;
            };
            match kind_data {
                NodeKindData::ExpressionStatement(statement) => {
                    statement.set_expression(ast, collapsed)
                }
                NodeKindData::IfStatement(statement) => statement.set_test(ast, collapsed),
                NodeKindData::ReturnStatement(statement) => {
                    statement.set_argument(ast, Some(collapsed))
                }
                NodeKindData::ThrowStatement(statement) => statement.set_argument(ast, collapsed),
                NodeKindData::SwitchStatement(statement) => {
                    statement.set_discriminant(ast, collapsed);
                }
                NodeKindData::ForStatement(statement) => {
                    statement.set_init(ast, Some(ForStatementInit::Expr(collapsed)));
                }
                NodeKindData::ForInStatement(statement) => statement.set_right(ast, collapsed),
                NodeKindData::ForOfStatement(statement) => statement.set_right(ast, collapsed),
                _ => unreachable!(),
            }
        }
    }

    /// Returns the remaining live read of a two-read binding in `Collapse::pairs`
    /// if the traversal has removed the other read and neither read has been
    /// invalidated.
    #[inline]
    fn active_pair_read(&mut self, binding: NodeId) -> Option<NodeId> {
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
        let removed = self.removed_reads.get_mut();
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
    fn first_pending(
        &mut self,
        ast: &Ast<'_>,
        list: SubRange<Stmt>,
        has_comments: bool,
    ) -> Option<usize> {
        let len = list.len();
        if len == 0 {
            return None;
        }
        let has_assignable = self.candidates.flags.has_collapse_assignable();
        let check_pairs =
            self.candidates.flags.has_collapse_pair() && self.removed_reads.get_mut().len() > 0;
        let decl_bind_mask = (if self.candidates.flags.has_collapse_binding() {
            BIND_COLLAPSE
        } else {
            0
        }) | (if check_pairs { BIND_COLLAPSE_PAIR } else { 0 });
        let mut need_uninit = !self.candidates.collapse.single_writes.get_mut().is_empty();
        let blocks = self.options.blocks;
        let mut earliest_uninit: Option<usize> = None;

        // Statements before the last are never tail statements.
        let mut head = list;
        let tail_range = head.split_off(len - 1);
        for (index, id) in head.iter().enumerate() {
            let statement = ast.get_node_in_sub_range(id);
            match ast.kind_data(statement.node_id()) {
                NodeKindData::ExpressionStatement(expression_statement) => {
                    if has_assignable
                        && self.is_pending_expr_stmt(
                            ast,
                            expression_statement.expression(ast),
                            has_comments,
                        )
                    {
                        return Some(earliest_uninit.unwrap_or(index));
                    }
                }
                NodeKindData::VariableDeclaration(declaration) => {
                    if decl_bind_mask == 0 && !need_uninit {
                        continue;
                    }
                    let (pending, has_uninit) = self.scan_var_decl_for_pending(
                        ast,
                        declaration,
                        false,
                        decl_bind_mask,
                        need_uninit,
                    );
                    if pending {
                        return Some(earliest_uninit.unwrap_or(index));
                    }
                    if has_uninit {
                        earliest_uninit = Some(index);
                        need_uninit = false;
                    }
                }
                NodeKindData::BlockStatement(block)
                    if blocks && !statements::declares_lexical(ast, block) =>
                {
                    let (pending, has_uninit) = self.scan_block_for_pending(
                        ast,
                        block,
                        false,
                        has_assignable,
                        decl_bind_mask,
                        need_uninit,
                        has_comments,
                    );
                    if pending {
                        return Some(earliest_uninit.unwrap_or(index));
                    }
                    if has_uninit {
                        earliest_uninit = Some(index);
                        need_uninit = false;
                    }
                }
                _ => {}
            }
        }

        // The last statement of `list` ends the list: an expression statement
        // has nothing after it to collapse into, and any uninitialized
        // declarator in it cannot pair with a later statement.
        let last = ast.get_node_in_sub_range(tail_range.first().unwrap());
        let tail_pending = match ast.kind_data(last.node_id()) {
            NodeKindData::VariableDeclaration(declaration) => {
                decl_bind_mask != 0
                    && self
                        .scan_var_decl_for_pending(ast, declaration, true, decl_bind_mask, false)
                        .0
            }
            NodeKindData::BlockStatement(block)
                if blocks && !statements::declares_lexical(ast, block) =>
            {
                self.scan_block_for_pending(
                    ast,
                    block,
                    true,
                    has_assignable,
                    decl_bind_mask,
                    false,
                    has_comments,
                )
                .0
            }
            _ => false,
        };
        tail_pending.then(|| earliest_uninit.unwrap_or(len - 1))
    }

    #[inline(always)]
    fn is_pending_expr_stmt(&self, ast: &Ast<'_>, expression: Expr, has_comments: bool) -> bool {
        match ast.expr_data(expression) {
            ExprData::AssignmentExpression(assignment) => self
                .assignable_target_node(
                    ast,
                    expression,
                    assignment.left(ast).node_id(),
                    has_comments,
                )
                .is_some(),
            ExprData::UpdateExpression(update) => self
                .assignable_target_node(
                    ast,
                    expression,
                    update.argument(ast).node_id(),
                    has_comments,
                )
                .is_some(),
            ExprData::SequenceExpression(sequence) => {
                self.is_pending_sequence(ast, sequence, has_comments)
            }
            ExprData::ParenthesizedExpression(paren) => self
                .assignable_reference_inner(ast, expression, paren.expression(ast), has_comments)
                .is_some(),
            _ => false,
        }
    }

    #[inline(never)]
    fn is_pending_sequence(
        &self,
        ast: &Ast<'_>,
        sequence: SequenceExpression,
        has_comments: bool,
    ) -> bool {
        sequence.expressions(ast).iter().any(|id| {
            self.is_pending_assignment_with_comments(
                ast,
                ast.get_node_in_sub_range(id),
                has_comments,
            )
        })
    }

    #[inline]
    fn scan_var_decl_for_pending(
        &mut self,
        ast: &Ast<'_>,
        declaration: VariableDeclaration,
        is_tail: bool,
        decl_bind_mask: u8,
        mut need_uninit: bool,
    ) -> (bool, bool) {
        let mut declarators = declaration.declarators(ast);
        if is_tail {
            let decl_len = declarators.len();
            if decl_len <= 1 {
                return (false, false);
            }
            let _ = declarators.split_off(decl_len - 1);
            debug_assert!(!need_uninit);
        }
        let mut has_uninit = false;
        for id in declarators.iter() {
            let declarator = ast.get_node_in_sub_range(id);
            if decl_bind_mask != 0 {
                let id_node = declarator.id(ast).node_id();
                if ast.node_kind(id_node) == NodeKind::BindingIdentifier {
                    let bits = self.candidates.flags.raw(id_node) & decl_bind_mask;
                    if bits != 0
                        && (bits & BIND_COLLAPSE != 0 || self.active_pair_read(id_node).is_some())
                    {
                        return (true, has_uninit);
                    }
                }
            }
            if need_uninit
                && self
                    .candidates
                    .collapse
                    .single_writes
                    .get_mut()
                    .has_declarator(declarator.node_id())
                && declarator.init(ast).is_none()
                && !declaration.declare(ast)
                && matches!(
                    declaration.kind(ast),
                    VariableKind::Var | VariableKind::Let | VariableKind::Const
                )
            {
                has_uninit = true;
                need_uninit = false;
            }
        }
        (false, has_uninit)
    }

    /// Checks whether a mergeable `BlockStatement` holds a value that later
    /// code can take, and when `need_uninit` is true, whether it holds an
    /// uninitialized declarator tracked by `single_writes`.
    #[allow(clippy::too_many_arguments)]
    fn scan_block_for_pending(
        &mut self,
        ast: &Ast<'_>,
        block: BlockStatement,
        is_tail: bool,
        has_assignable: bool,
        decl_bind_mask: u8,
        mut need_uninit: bool,
        has_comments: bool,
    ) -> (bool, bool) {
        let body = block.body(ast);
        let body_len = body.len();
        let mut has_uninit = false;
        for (i, id) in body.iter().enumerate() {
            let stmt_is_tail = is_tail && i + 1 == body_len;
            let statement = ast.get_node_in_sub_range(id);
            let (pending, uninit) = match ast.kind_data(statement.node_id()) {
                NodeKindData::ExpressionStatement(expression_statement) => {
                    if stmt_is_tail || !has_assignable {
                        (false, false)
                    } else {
                        (
                            self.is_pending_expr_stmt(
                                ast,
                                expression_statement.expression(ast),
                                has_comments,
                            ),
                            false,
                        )
                    }
                }
                NodeKindData::VariableDeclaration(declaration) => {
                    let check_uninit = need_uninit && !stmt_is_tail;
                    if decl_bind_mask == 0 && !check_uninit {
                        (false, false)
                    } else {
                        self.scan_var_decl_for_pending(
                            ast,
                            declaration,
                            stmt_is_tail,
                            decl_bind_mask,
                            check_uninit,
                        )
                    }
                }
                NodeKindData::BlockStatement(inner)
                    if !statements::declares_lexical(ast, inner) =>
                {
                    self.scan_block_for_pending(
                        ast,
                        inner,
                        stmt_is_tail,
                        has_assignable,
                        decl_bind_mask,
                        need_uninit && !stmt_is_tail,
                        has_comments,
                    )
                }
                _ => (false, false),
            };
            if pending {
                return (true, has_uninit);
            }
            if uninit {
                has_uninit = true;
                need_uninit = false;
            }
        }
        (false, has_uninit)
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
        let mut tail = list;
        let tail = if start == 0 {
            tail
        } else {
            tail.split_off(start)
        };
        statements.reserve(tail.len());
        if !self.options.blocks {
            statements.extend(tail.iter().map(|id| Some(ast.get_node_in_sub_range(id))));
            return;
        }
        for id in tail.iter() {
            let statement = ast.get_node_in_sub_range(id);
            if let NodeKindData::BlockStatement(block) = ast.kind_data(statement.node_id())
                && !statements::declares_lexical(ast, block)
            {
                self.flatten_from(ast, block.body(ast), 0, statements);
            } else {
                statements.push(Some(statement));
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
        has_comments: bool,
    ) -> bool {
        let Some(statement) = buffers.statements[index] else {
            return false;
        };
        let mut changed = false;
        let kind_data = ast.kind_data(statement.node_id());
        match kind_data {
            NodeKindData::EmptyStatement(_) => {}
            NodeKindData::Function(_) if buffers.scope_list => {}
            NodeKindData::ExpressionStatement(expression_statement) => {
                let expression = expression_statement.expression(ast);
                let (collapsed, known_clean) = if buffers.is_empty() {
                    (None, None)
                } else {
                    self.collapse_into(ast, buffers, expression, TRUTHY | UNUSED, has_comments)
                };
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
                    self.push_expression_items(
                        ast,
                        buffers,
                        index,
                        expression,
                        known_clean,
                        has_comments,
                    );
                }
            }
            NodeKindData::VariableDeclaration(declaration)
                if matches!(
                    declaration.kind(ast),
                    VariableKind::Var | VariableKind::Let | VariableKind::Const
                ) && !declaration.declare(ast) =>
            {
                let declarators = declaration.declarators(ast);
                let decl_len = declarators.len();
                let track_uninit = !self.candidates.collapse.single_writes.get_mut().is_empty();
                for (decl_idx, id) in declarators.iter().enumerate() {
                    let declarator = ast.get_node_in_sub_range(id);
                    let mut init = declarator.init(ast);
                    if let Some(expr) = init
                        && !buffers.is_empty()
                        && let (Some(collapsed), _) =
                            self.collapse_into(ast, buffers, expr, NAMING_POSITION, has_comments)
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
                        .pending_declarator(ast, declaration, declarator, init, has_comments)
                        .map(|search| search.map(|search| (search, None)));
                    let is_uninit = init.is_none()
                        && track_uninit
                        && self
                            .candidates
                            .collapse
                            .single_writes
                            .get_mut()
                            .has_declarator(declarator.node_id())
                        && (!has_comments
                            || !annotations::has_comments(
                                ast,
                                ast.span(declarator.node_id()),
                                ast.span(declaration.node_id()).start,
                            ));
                    if decl_len == 1 && !is_uninit {
                        match pending {
                            Some(Some(_)) => {
                                buffers.push(ast, Item::Declarator(declarator), index, pending);
                            }
                            Some(None) => {}
                            None => buffers.strict.clear(),
                        }
                    } else {
                        let item_index = buffers.items.len();
                        buffers.push(ast, Item::Declarator(declarator), index, pending);
                        if is_uninit {
                            buffers
                                .uninitialized
                                .insert(declarator.node_id(), item_index);
                        }
                    }
                }
            }
            _ => {
                if buffers.is_empty() {
                    return false;
                }
                changed =
                    self.collapse_leading(ast, buffers, index, statement, kind_data, has_comments);
                // A rewritten `if` can become an expression statement or block.
                if let Some(replacement) = buffers.statements[index]
                    && replacement != statement
                {
                    match ast.kind_data(replacement.node_id()) {
                        NodeKindData::ExpressionStatement(expression_statement) => {
                            if !is_tail {
                                let expression = expression_statement.expression(ast);
                                self.push_expression_items(
                                    ast,
                                    buffers,
                                    index,
                                    expression,
                                    None,
                                    has_comments,
                                );
                            }
                        }
                        NodeKindData::BlockStatement(_) => {
                            buffers.exposed_block = true;
                            buffers.clear_pending();
                        }
                        _ => buffers.clear_pending(),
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
        ast: &Ast<'_>,
        buffers: &mut Buffers,
        index: usize,
        expression: Expr,
        known_clean: Option<bool>,
        has_comments: bool,
    ) {
        let data = ast.expr_data(expression);
        if let ExprData::SequenceExpression(sequence) = data {
            for id in sequence.expressions(ast).iter() {
                let item = ast.get_node_in_sub_range(id);
                let pending = self.pending_item_data(
                    ast,
                    buffers,
                    item,
                    ast.expr_data(item),
                    None,
                    has_comments,
                );
                buffers.push(ast, Item::Expr(item), index, pending);
            }
        } else {
            let pending =
                self.pending_item_data(ast, buffers, expression, data, known_clean, has_comments);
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
        kind_data: NodeKindData,
        has_comments: bool,
    ) -> bool {
        match kind_data {
            NodeKindData::IfStatement(if_statement) => {
                let test = if_statement.test(ast);
                let (Some(collapsed), _) =
                    self.collapse_into(ast, buffers, test, TRUTHY, has_comments)
                else {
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
            NodeKindData::ReturnStatement(return_statement) => {
                let Some(argument) = return_statement.argument(ast) else {
                    return false;
                };
                let (Some(collapsed), _) =
                    self.collapse_into(ast, buffers, argument, 0, has_comments)
                else {
                    return false;
                };
                return_statement.set_argument(ast, Some(collapsed));
                true
            }
            NodeKindData::ThrowStatement(throw_statement) => {
                let argument = throw_statement.argument(ast);
                let (Some(collapsed), _) =
                    self.collapse_into(ast, buffers, argument, 0, has_comments)
                else {
                    return false;
                };
                throw_statement.set_argument(ast, collapsed);
                true
            }
            NodeKindData::SwitchStatement(switch_statement) => {
                let discriminant = switch_statement.discriminant(ast);
                let (Some(collapsed), _) =
                    self.collapse_into(ast, buffers, discriminant, 0, has_comments)
                else {
                    return false;
                };
                switch_statement.set_discriminant(ast, collapsed);
                true
            }
            NodeKindData::ForStatement(for_statement) => {
                match for_statement
                    .init(ast)
                    .map(|init| ast.for_statement_init_data(init))
                {
                    Some(ForStatementInitData::Expr(init)) => {
                        let (Some(collapsed), _) =
                            self.collapse_into(ast, buffers, init, TRUTHY | UNUSED, has_comments)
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
                        self.collapse_first_init(ast, buffers, declaration, has_comments)
                    }
                    _ => false,
                }
            }
            NodeKindData::ForInStatement(for_in) => {
                if !is_plain_loop_left(ast, ast.for_statement_left_data(for_in.left(ast))) {
                    return false;
                }
                let right = for_in.right(ast);
                let (Some(collapsed), _) = self.collapse_into(ast, buffers, right, 0, has_comments)
                else {
                    return false;
                };
                for_in.set_right(ast, collapsed);
                true
            }
            NodeKindData::ForOfStatement(for_of) => {
                if !is_plain_loop_left(ast, ast.for_statement_left_data(for_of.left(ast))) {
                    return false;
                }
                let right = for_of.right(ast);
                let (Some(collapsed), _) = self.collapse_into(ast, buffers, right, 0, has_comments)
                else {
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
        has_comments: bool,
    ) -> bool {
        for id in declaration.declarators(ast).iter() {
            let declarator = ast.get_node_in_sub_range(id);
            let Some(init) = declarator.init(ast) else {
                if ast.node_kind(declarator.id(ast).node_id()) == NodeKind::BindingIdentifier {
                    continue;
                }
                return false;
            };
            let (Some(collapsed), _) =
                self.collapse_into(ast, buffers, init, NAMING_POSITION, has_comments)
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
        has_comments: bool,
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
            let span = ast.span(target.node_id());
            if buffers.pure.len() == 1 {
                let (read_start, _, pending) = buffers.pure[0];
                if (span.start > span.end || (read_start >= span.start && read_start < span.end))
                    && let Walk::Found(replacement) =
                        self.walk(ast, &pending.search, current, flags)
                {
                    collapsed = true;
                    if let Some(replacement) = replacement {
                        current = replacement;
                    }
                    buffers.pure.clear();
                    buffers.items[pending.item] = None;
                }
            } else {
                if buffers.pure_unsorted {
                    buffers
                        .pure
                        .sort_unstable_by_key(|&(start, index, _)| (start, index));
                    buffers.pure_unsorted = false;
                }
                // A sequence that ends with a value that moved from earlier code has
                // a span that ends before it starts and does not cover its reads, so
                // all values are searched.
                let (lo, hi) = if span.start <= span.end {
                    if buffers.pure[0].0 >= span.end || buffers.pure.last().unwrap().0 < span.start
                    {
                        (0, 0)
                    } else {
                        let lo = buffers
                            .pure
                            .partition_point(|&(start, _, _)| start < span.start);
                        let hi = lo
                            + buffers.pure[lo..].partition_point(|&(start, _, _)| start < span.end);
                        (lo, hi)
                    }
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
                            target: Target::Pure,
                            value: target,
                            strict: false,
                            callee: true,
                            suspends: false,
                        };
                        // Compressing a sequence again can move values in it.
                        let outer = if self.collapse_depth > 0 {
                            Some(std::mem::take(&mut self.collapse_pure))
                        } else {
                            if !self.collapse_pure.reads.is_empty() {
                                self.collapse_pure.reads.clear();
                            }
                            self.collapse_pure.moved.clear();
                            None
                        };
                        for (offset, &(_, _, pending)) in buffers.pure[lo..hi].iter().enumerate() {
                            if let Target::Read(read) = pending.search.target {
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
                            if !self.collapse_pure.reads.is_empty() {
                                self.collapse_pure.reads.clear();
                            }
                            self.collapse_pure.moved.clear();
                        }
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
            if let Target::Read(read) = pending.search.target {
                let span = ast.span(current.node_id());
                if span.start <= span.end && ast.span(read).start >= span.end {
                    break;
                }
                if !self.candidates.collapse.alias_calls.is_empty()
                    && self.candidates.collapse.alias_calls.contains_key(&read)
                    && self.should_keep_callee_alias(
                        ast,
                        buffers,
                        read,
                        &mut current,
                        &mut collapsed,
                        flags,
                    )
                {
                    break;
                }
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
                    && let Some(fallback) = self.pending_assignment(ast, item, has_comments) =>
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

    #[cold]
    #[inline(never)]
    fn should_keep_callee_alias(
        &mut self,
        ast: &mut Ast<'_>,
        buffers: &mut Buffers,
        read: NodeId,
        current: &mut Expr,
        collapsed: &mut bool,
        flags: Flags,
    ) -> bool {
        let alias = &self.candidates.collapse.alias_calls[&read];
        if buffers.strict.len() > 1
            && !alias.call.arguments(ast).is_empty()
            && super::reduce::expr_contains_ident(ast, *current, read)
            && let Some(expr) = self.collapse_alias_arguments(ast, buffers, *current, flags)
        {
            *current = expr;
            *collapsed = true;
        }
        let alias = &self.candidates.collapse.alias_calls[&read];
        // A collapsed argument can expose a dense array after
        // walk_arguments. Check the alias against its final arity.
        let arguments = alias.call.arguments(ast);
        if *collapsed
            && arguments.iter().any(|slot| {
                matches!(ast.argument_data(ast.get_node_in_sub_range(slot)),
                    ArgumentData::SpreadElement(spread) if self.can_flatten_spread(ast, spread))
            })
            && super::reduce::expr_contains_ident(ast, *current, read)
        {
            let flat = super::flatten_call_arguments(ast, arguments);
            alias.call.set_arguments(ast, flat);
        }
        alias.shadows.as_ref().is_some_and(|bindings| {
            !bindings
                .iter()
                .any(|&id| self.shadow_survives(ast, buffers, id, alias.call))
        }) || alias
            .trim
            .as_ref()
            .is_some_and(|trim| trim.would_trim(ast, alias.call, &self.candidates.flags))
    }

    /// A stable callee read lets earlier initializers move into the
    /// arguments even if the alias has to stay. Check which shadows and
    /// effects remain after those moves before deciding on the alias.
    fn collapse_alias_arguments(
        &mut self,
        ast: &mut Ast<'_>,
        buffers: &mut Buffers,
        mut current: Expr,
        flags: Flags,
    ) -> Option<Expr> {
        let len = buffers.strict.len();
        let alias = buffers.strict.last()?.search.value;
        while buffers.strict.len() > 1 {
            let i = buffers.strict.len() - 2;
            let earlier = buffers.strict[i];
            if !self.is_clean(ast, alias, earlier.search.suspends)
                || matches!(earlier.search.target, Target::Read(id)
                    if self.candidates.collapse.alias_calls.contains_key(&id))
            {
                break;
            }
            let Walk::Found(replacement) = self.walk(ast, &earlier.search, current, flags) else {
                break;
            };
            current = replacement.unwrap_or(current);
            buffers.strict.remove(i);
            buffers.items[earlier.item] = None;
            if let Some(declarator) = earlier.drop_declarator {
                buffers.items[declarator] = None;
            }
        }
        (len != buffers.strict.len()).then_some(current)
    }

    /// A repeated read must actually disappear before its initializer
    /// can move. An earlier declarator that is still in the list after its
    /// pending value was discarded also keeps shadowing the capture.
    fn shadow_survives(
        &self,
        ast: &Ast<'_>,
        buffers: &Buffers,
        binding: NodeId,
        call: CallExpression,
    ) -> bool {
        let collapse = &self.candidates.collapse;
        let removed = self.removed_reads.borrow();
        if let Some(&(first, second)) = collapse.pairs.get(&binding)
            && !removed.contains(first)
            && !removed.contains(second)
        {
            return true;
        }
        if let Some(group) = collapse.groups.get(&binding)
            && group
                .iter()
                .filter(|&&id| !removed.contains(id))
                .nth(1)
                .is_some()
        {
            return true;
        }
        let Some(i) = buffers.items.iter().rposition(|item| {
            matches!(item, Some(Item::Declarator(decl)) if decl.id(ast).node_id() == binding)
        }) else {
            return false;
        };
        if let Some((_, _, pending)) = buffers.pure.iter().find(|&&(_, item, _)| item == i) {
            // Pure values can still reach a later read, but the walk has
            // already tried every read in these arguments.
            return matches!(pending.search.target, Target::Read(read)
                if super::reduce::expr_contains_ident(ast, Expr::CallExpression(call), read));
        }
        // The argument walk already tried the strict initializers. Any
        // remaining one must run before the call, even if an argument
        // reads it after another effect or behind a short circuit.
        true
    }

    /// The value of a declarator that a later read can take: `Some(None)`
    /// for a `var` declarator without initializer, which runs no code, and
    /// `None` for a declarator that later values cannot move past.
    fn pending_declarator(
        &mut self,
        ast: &Ast<'_>,
        declaration: VariableDeclaration,
        declarator: VariableDeclarator,
        init: Option<Expr>,
        has_comments: bool,
    ) -> Option<Option<Search>> {
        let binding_id = declarator.id(ast).node_id();
        if ast.node_kind(binding_id) != NodeKind::BindingIdentifier {
            return None;
        }
        let Some(init) = init else {
            return (declaration.kind(ast) == VariableKind::Var).then_some(None);
        };
        let flags = &self.candidates.flags;
        let bits = flags.raw(binding_id);
        let read = if flags.has_collapse_binding() && bits & BIND_COLLAPSE != 0 {
            let collapse = &self.candidates.collapse;
            let &read = collapse.reads.get(&binding_id)?;
            if !collapse.invalidated_reads.is_known_empty()
                && collapse.invalidated_reads.contains(read)
            {
                return None;
            }
            read
        } else if flags.has_collapse_pair()
            && bits & BIND_COLLAPSE_PAIR != 0
            && self.removed_reads.get_mut().len() > 0
        {
            self.active_pair_read(binding_id)?
        } else {
            return None;
        };
        // An anonymous function or class takes its name from the binding.
        if (self.options.keep_fn_names || self.options.keep_class_names)
            && crate::mangle::takes_name(
                ast,
                init,
                self.options.keep_fn_names,
                self.options.keep_class_names,
            )
        {
            return None;
        }
        if has_comments {
            let start = ast.span(declaration.node_id()).start;
            if annotations::has_comments(ast, ast.span(declarator.node_id()), start) {
                return None;
            }
        }
        let collapse = &self.candidates.collapse;
        let strict = may_have_side_effects(ast, init);
        let callee = !is_member(ast, init)
            && (collapse.dynamic.is_known_empty()
                || !collapse
                    .dynamic
                    .contains(skip_parentheses(ast, init).node_id()));
        let suspends = self.expr_suspends(ast, init);
        Some(Some(Search {
            target: Target::Read(read),
            value: init,
            strict,
            callee,
            suspends,
        }))
    }

    /// The value of an expression item that a later read can take:
    /// `Some(None)` for an item without effects, which values can move
    /// past, and `None` for other items that are not assignments to a local
    /// variable.
    #[inline]
    fn pending_item(
        &mut self,
        ast: &Ast<'_>,
        buffers: &Buffers,
        item: Expr,
        known_clean: Option<bool>,
        has_comments: bool,
    ) -> Option<Option<(Search, Option<usize>)>> {
        self.pending_item_data(
            ast,
            buffers,
            item,
            ast.expr_data(item),
            known_clean,
            has_comments,
        )
    }

    fn pending_item_data(
        &mut self,
        ast: &Ast<'_>,
        buffers: &Buffers,
        item: Expr,
        data: ExprData,
        known_clean: Option<bool>,
        has_comments: bool,
    ) -> Option<Option<(Search, Option<usize>)>> {
        let has_assignable = self.candidates.flags.has_collapse_assignable();
        if has_assignable || !buffers.uninitialized.is_empty() {
            let unwrapped = match data {
                ExprData::ParenthesizedExpression(paren) => {
                    ast.expr_data(skip_parentheses(ast, paren.expression(ast)))
                }
                other => other,
            };
            let target_node = match unwrapped {
                ExprData::AssignmentExpression(assignment) => {
                    let node = assignment.left(ast).node_id();
                    if !buffers.uninitialized.is_empty()
                        && assignment.operator(ast) == AssignmentOperator::Assign
                        && let NodeKindData::IdentifierReference(reference) = ast.kind_data(node)
                        && let Some((search, declarator)) = self.pending_droppable_assignment(
                            ast,
                            buffers,
                            item,
                            assignment,
                            reference,
                            has_comments,
                        )
                    {
                        return Some(Some((search, Some(declarator))));
                    }
                    Some(node)
                }
                // The value of an item that is not the last one is unused, so
                // `a++` moves as `++a`, whose value is what a later read sees.
                ExprData::UpdateExpression(update) => Some(update.argument(ast).node_id()),
                _ => None,
            };
            if let Some(target_node) = target_node
                && has_assignable
                && let Some(reference) =
                    self.assignable_target_node(ast, item, target_node, has_comments)
            {
                return Some(Some((
                    Search {
                        target: Target::Name(reference.name(ast)),
                        value: item,
                        strict: true,
                        callee: true,
                        suspends: self.expr_suspends(ast, item),
                    },
                    None,
                )));
            }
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

    /// If `assignment` is the sole remaining plain assignment to an
    /// uninitialized single-read local variable whose declarator is in
    /// `buffers`, returns the search that moves its right-hand side and the
    /// item index of the declarator to remove with it.
    fn pending_droppable_assignment(
        &mut self,
        ast: &Ast<'_>,
        buffers: &Buffers,
        item: Expr,
        assignment: AssignmentExpression,
        reference: IdentifierReference,
        has_comments: bool,
    ) -> Option<(Search, usize)> {
        let (declarator, read) = self
            .candidates
            .collapse
            .single_writes
            .get_mut()
            .sole_write(reference.node_id())?;
        let &declarator_item = buffers.uninitialized.get(&declarator)?;
        if has_comments {
            let span = ast.span(item.node_id());
            if annotations::has_comments(ast, span, span.start) {
                return None;
            }
        }
        let value = assignment.right(ast);
        if (self.options.keep_fn_names || self.options.keep_class_names)
            && crate::mangle::takes_name(
                ast,
                value,
                self.options.keep_fn_names,
                self.options.keep_class_names,
            )
        {
            return None;
        }
        let collapse = &self.candidates.collapse;
        let callee = !is_member(ast, value)
            && (collapse.dynamic.is_known_empty()
                || !collapse
                    .dynamic
                    .contains(skip_parentheses(ast, value).node_id()));
        let suspends = self.expr_suspends(ast, value);
        Some((
            Search {
                target: Target::Read(read),
                value,
                strict: true,
                callee,
                suspends,
            },
            declarator_item,
        ))
    }

    /// Returns the assigned local identifier reference if `target_node` (the
    /// left-hand side of an assignment or argument of an update inside `item`)
    /// targets an assignable local variable without blocking comments. Caller
    /// must ensure `has_collapse_assignable()`.
    #[inline(always)]
    fn assignable_target_node(
        &self,
        ast: &Ast<'_>,
        item: Expr,
        target_node: NodeId,
        has_comments: bool,
    ) -> Option<IdentifierReference> {
        debug_assert!(self.candidates.flags.has_collapse_assignable());
        let NodeKindData::IdentifierReference(reference) = ast.kind_data(target_node) else {
            return None;
        };
        if self.candidates.flags.raw(reference.node_id()) & EXPR_COLLAPSE_ASSIGNABLE == 0 {
            return None;
        }
        if has_comments {
            let span = ast.span(item.node_id());
            if annotations::has_comments(ast, span, span.start) {
                return None;
            }
        }
        Some(reference)
    }

    /// Unwraps parentheses around `inner` (inside `item`) and checks whether
    /// it is an assignable local assignment or update without blocking
    /// comments.
    #[cold]
    #[inline(never)]
    fn assignable_reference_inner(
        &self,
        ast: &Ast<'_>,
        item: Expr,
        inner: Expr,
        has_comments: bool,
    ) -> Option<IdentifierReference> {
        let target_node = match ast.expr_data(skip_parentheses(ast, inner)) {
            ExprData::AssignmentExpression(assignment) => assignment.left(ast).node_id(),
            // The value of an item that is not the last one is unused, so
            // `a++` moves as `++a`, whose value is what a later read sees.
            ExprData::UpdateExpression(update) => update.argument(ast).node_id(),
            _ => return None,
        };
        self.assignable_target_node(ast, item, target_node, has_comments)
    }

    /// Lightweight check for whether `item` is an assignment or update to a
    /// local variable that a later read can take, without walking `item` for
    /// suspension or nesting depth. Caller must ensure `has_collapse_assignable()`.
    #[inline(always)]
    fn is_pending_assignment_with_comments(
        &self,
        ast: &Ast<'_>,
        item: Expr,
        has_comments: bool,
    ) -> bool {
        match ast.expr_data(item) {
            ExprData::AssignmentExpression(assignment) => self
                .assignable_target_node(ast, item, assignment.left(ast).node_id(), has_comments)
                .is_some(),
            ExprData::UpdateExpression(update) => self
                .assignable_target_node(ast, item, update.argument(ast).node_id(), has_comments)
                .is_some(),
            ExprData::ParenthesizedExpression(paren) => self
                .assignable_reference_inner(ast, item, paren.expression(ast), has_comments)
                .is_some(),
            _ => false,
        }
    }

    /// The assignment or update to a local variable that a later read can take.
    fn pending_assignment(&self, ast: &Ast<'_>, item: Expr, has_comments: bool) -> Option<Search> {
        if !self.candidates.flags.has_collapse_assignable() {
            return None;
        }
        let reference = match ast.expr_data(item) {
            ExprData::AssignmentExpression(assignment) => self.assignable_target_node(
                ast,
                item,
                assignment.left(ast).node_id(),
                has_comments,
            )?,
            ExprData::UpdateExpression(update) => self.assignable_target_node(
                ast,
                item,
                update.argument(ast).node_id(),
                has_comments,
            )?,
            ExprData::ParenthesizedExpression(paren) => {
                self.assignable_reference_inner(ast, item, paren.expression(ast), has_comments)?
            }
            _ => return None,
        };
        Some(Search {
            target: Target::Name(reference.name(ast)),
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
        if count < 2 {
            return None;
        }
        let has_comments = !ast.comments().is_empty();
        // Most sequences have no assignment to move.
        let mut prefix = expressions;
        let _ = prefix.split_off(count - 1);
        let first = prefix.iter().position(|id| {
            self.is_pending_assignment_with_comments(
                ast,
                ast.get_node_in_sub_range(id),
                has_comments,
            )
        })?;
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
        let mut tail = expressions;
        let tail = if first == 0 {
            tail
        } else {
            tail.split_off(first)
        };
        let tail_len = tail.len();
        for (index, id) in tail.iter().enumerate() {
            let mut item = ast.get_node_in_sub_range(id);
            let is_last = index + 1 == tail_len;
            let item_flags = if unused || !is_last {
                TRUTHY | UNUSED
            } else {
                last_flags
            };
            let (collapsed, known_clean) = if buffers.is_empty() {
                (None, None)
            } else {
                self.collapse_into(ast, &mut buffers, item, item_flags, has_comments)
            };
            if let Some(collapsed) = collapsed {
                changed = true;
                item = collapsed;
            }
            let pending = if is_last {
                None
            } else {
                self.pending_item(ast, &buffers, item, known_clean, has_comments)
            };
            buffers.push(ast, Item::Expr(item), 0, pending);
        }
        let result = if changed {
            if first > 0 {
                let mut skipped = expressions;
                let _ = skipped.split_off(first);
                buffers
                    .kept
                    .extend(skipped.iter().map(|id| ast.get_node_in_sub_range(id)));
            }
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

    /// Whether the identifier reference `read` has no effects that a moved
    /// value can observe or change, for a value that `suspends` its function
    /// or not. In a `try` block with a `catch` clause, also in a function in
    /// it, a global read stays in order: a missing global throws, and the
    /// handler can observe whether the value ran.
    #[inline]
    fn is_clean_read(&self, read: Expr, suspends: bool) -> bool {
        let id = read.node_id();
        self.candidates
            .flags
            .is_collapse_stable_or_captured(id, suspends)
            || (!self.in_try() && self.candidates.collapse.unassigned_globals.contains(id))
    }

    /// Whether `member` is a static property of a namespace in
    /// [`Collapse::namespaces`] that is data, such as `Object.assign` or
    /// `console.log`.
    fn is_namespace_data(&self, ast: &Ast<'_>, member: MemberExpression) -> bool {
        let namespaces = &self.candidates.collapse.namespaces;
        if member.computed(ast) || namespaces.is_known_empty() {
            return false;
        }
        let object = skip_parentheses(ast, member.object(ast));
        if !namespaces.contains(object.node_id()) {
            return false;
        }
        match ast.expr_data(object) {
            // Hosts can also give `console` accessors, such as `_stdout` in
            // Node.js, so only the methods of the Console Standard are data.
            ExprData::IdentifierReference(reference)
                if ast.get_utf8(reference.name(ast)) == "console" =>
            {
                super::calls::property_name(ast, member).is_some_and(is_console_method)
            }
            _ => true,
        }
    }

    /// Whether `expr` has no effects that a moved value can observe or
    /// change, for a value that `suspends` its function or not. Nothing is
    /// replaced.
    fn is_clean(&self, ast: &Ast<'_>, expr: Expr, suspends: bool) -> bool {
        match ast.expr_data(expr) {
            ExprData::IdentifierReference(_) => self.is_clean_read(expr, suspends),
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::MetaProperty(_)
            | ExprData::Function(_)
            | ExprData::ArrowFunctionExpression(_) => true,
            ExprData::ParenthesizedExpression(parenthesized) => {
                self.is_clean(ast, parenthesized.expression(ast), suspends)
            }
            ExprData::SequenceExpression(sequence) => sequence
                .expressions(ast)
                .iter()
                .all(|id| self.is_clean(ast, ast.get_node_in_sub_range(id), suspends)),
            ExprData::UnaryExpression(unary) => match unary.operator(ast) {
                UnaryOperator::Delete => false,
                UnaryOperator::Typeof | UnaryOperator::Void | UnaryOperator::LogicalNot => {
                    self.is_clean(ast, unary.argument(ast), suspends)
                }
                UnaryOperator::Negate | UnaryOperator::Positive | UnaryOperator::BitwiseNot => {
                    Value::of(ast, expr).is_some()
                        && self.is_clean(ast, unary.argument(ast), suspends)
                }
            },
            ExprData::BinaryExpression(binary) => {
                (matches!(
                    binary.operator(ast),
                    BinaryOperator::StrictEqual | BinaryOperator::StrictNotEqual
                ) || Value::of(ast, expr).is_some())
                    && self.is_clean(ast, binary.left(ast), suspends)
                    && self.is_clean(ast, binary.right(ast), suspends)
            }
            ExprData::LogicalExpression(logical) => {
                self.is_clean(ast, logical.left(ast), suspends)
                    && self.is_clean(ast, logical.right(ast), suspends)
            }
            ExprData::ConditionalExpression(conditional) => {
                self.is_clean(ast, conditional.test(ast), suspends)
                    && self.is_clean(ast, conditional.consequent(ast), suspends)
                    && self.is_clean(ast, conditional.alternate(ast), suspends)
            }
            ExprData::MemberExpression(member) => {
                !member.optional(ast)
                    && self.is_namespace_data(ast, member)
                    && self.is_clean(ast, member.object(ast), suspends)
            }
            ExprData::TemplateLiteral(template) => template.expressions(ast).iter().all(|id| {
                let item = ast.get_node_in_sub_range(id);
                Value::of(ast, item).is_some() && self.is_clean(ast, item, suspends)
            }),
            ExprData::ArrayExpression(array) => array.elements(ast).iter().all(|id| {
                let Some(element) = ast.get_node_in_sub_range(id) else {
                    return true;
                };
                match ast.argument_data(element) {
                    ArgumentData::Expr(element) => self.is_clean(ast, element, suspends),
                    ArgumentData::SpreadElement(_) => false,
                }
            }),
            ExprData::ObjectExpression(object) => object.properties(ast).iter().all(|id| match ast
                .object_property_kind_data(ast.get_node_in_sub_range(id))
            {
                ObjectPropertyKindData::ObjectProperty(property) => {
                    if property.computed(ast)
                        && let PropertyKeyData::Expr(key) = ast.property_key_data(property.key(ast))
                        && (Value::of(ast, key).is_none() || !self.is_clean(ast, key, suspends))
                    {
                        return false;
                    }
                    self.is_clean(ast, property.value(ast), suspends)
                }
                ObjectPropertyKindData::SpreadElement(_) => false,
            }),
            _ => false,
        }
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
        let several = matches!(search.target, Target::Pure);
        if several && self.collapse_pure.reads.is_empty() {
            return Walk::Clean;
        }
        match ast.expr_data(expr) {
            ExprData::IdentifierReference(reference) => {
                if let Some(value) =
                    self.found_ident(ast, search, reference, self.collapse_depth + 1)
                {
                    prefix_update(ast, search, value);
                    self.collapse_depth += 1;
                    let value = self.move_unnamed(ast, value, flags);
                    let moved = self.compress_moved(ast, value, flags);
                    self.collapse_depth -= 1;
                    return Walk::Found(Some(moved));
                }
                if !search.strict || self.is_clean_read(expr, search.suspends) {
                    Walk::Clean
                } else {
                    Walk::Dirty
                }
            }
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::MetaProperty(_)
            | ExprData::Function(_)
            | ExprData::ArrowFunctionExpression(_) => Walk::Clean,
            data => self.walk_compound(ast, search, expr, data, flags, several),
        }
    }

    #[inline]
    fn walk_compound(
        &mut self,
        ast: &mut Ast<'_>,
        search: &Search,
        expr: Expr,
        data: ExprData,
        flags: Flags,
        several: bool,
    ) -> Walk {
        // A walk for several reads goes on after a replaced read, and
        // compresses `expr` again once.
        let mut found = false;
        self.collapse_depth += 1;
        let mut walk = self.walk_expr(ast, search, expr, data, flags, several, &mut found);
        if found {
            walk = Walk::Found(self.recompress(ast, expr, flags));
        }
        self.collapse_depth -= 1;
        walk
    }

    /// Walks compound `expr` for `walk`. A walk for several reads sets `found`
    /// when it replaced a read in a child of `expr`.
    #[allow(clippy::too_many_arguments)]
    fn walk_expr(
        &mut self,
        ast: &mut Ast<'_>,
        search: &Search,
        expr: Expr,
        data: ExprData,
        flags: Flags,
        several: bool,
        found: &mut bool,
    ) -> Walk {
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
        match data {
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
                    let argument = unary.argument(ast);
                    // `typeof` does not throw for an undeclared name, which
                    // the value would read.
                    if self.refuses(ast, search, argument, |value| {
                        matches!(
                            ast.expr_data(skip_parentheses(ast, value.value)),
                            ExprData::IdentifierReference(_)
                        )
                    }) {
                        return Walk::Refused;
                    }
                    visit!(argument, REFERENCE_POSITION | TYPEOF_MEMBER, new => unary.set_argument(ast, new));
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
                    if search.strict && Value::of(ast, expr).is_none() {
                        return Walk::Dirty;
                    }
                }
            },
            ExprData::BinaryExpression(binary) => {
                visit!(binary.left(ast), new => binary.set_left(ast, new));
                visit!(binary.right(ast), new => binary.set_right(ast, new));
                // Other operators convert their operands.
                if search.strict
                    && !matches!(
                        binary.operator(ast),
                        BinaryOperator::StrictEqual | BinaryOperator::StrictNotEqual
                    )
                    && Value::of(ast, expr).is_none()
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
                let op = assignment.operator(ast);
                let compound = op != AssignmentOperator::Assign;
                let mut right_flags = 0;
                match ast.kind_data(assignment.left(ast).node_id()) {
                    // A compound assignment reads the target first.
                    NodeKindData::IdentifierReference(_) => {
                        if compound {
                            effect!();
                        } else {
                            right_flags = NAMING_POSITION;
                        }
                    }
                    NodeKindData::MemberExpression(member) => {
                        let object = member.object(ast);
                        // Like terser, `a = b; a.c = d` keeps its form.
                        if self.refuses(ast, search, object, |value| {
                            assigns_identifier(ast, value.value)
                        }) {
                            return Walk::Fail;
                        }
                        visit!(object, new => member.set_object(ast, new));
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
                    op,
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
                let computed = member.computed(ast);
                if computed
                    && let PropertyKeyData::Expr(key) = ast.property_key_data(member.property(ast))
                {
                    visit!(key, new => member.set_property(ast, PropertyKey::Expr(new)));
                }
                // A static property of a standard global object, such as
                // `Object.assign`, is data.
                if search.strict && self.is_namespace_data(ast, member) {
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
                if ast.node_kind(callee.node_id()) != NodeKind::Super {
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
                    if search.strict && Value::of(ast, ast.get_node_in_sub_range(id)).is_none() {
                        return Walk::Fail;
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
                            if property.computed(ast)
                                && let PropertyKeyData::Expr(key) =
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
                                if search.strict
                                    && property.computed(ast)
                                    && matches!(
                                        ast.property_key_data(property.key(ast)),
                                        PropertyKeyData::Expr(key) if Value::of(ast, key).is_none()
                                    )
                                {
                                    return Walk::Fail;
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

    /// The value that replaces `reference` if it is a read that `search` finds.
    /// A walk for several reads finds each read once. A value that would
    /// nest more than `MAX_DEPTH` expressions deep at the read stays, so
    /// that a long chain of moves does not nest too deeply for a parser.
    #[inline]
    fn found_ident(
        &mut self,
        ast: &Ast<'_>,
        search: &Search,
        reference: IdentifierReference,
        depth: u32,
    ) -> Option<Expr> {
        self.found_ident_with(ast, search, reference, depth, |_| ())
            .map(|(value, _)| value)
    }

    /// Like `found_ident`, also returning `extra(matched)` for the matched `Search`.
    #[inline]
    fn found_ident_with<T>(
        &mut self,
        ast: &Ast<'_>,
        search: &Search,
        reference: IdentifierReference,
        depth: u32,
        extra: impl FnOnce(&Search) -> T,
    ) -> Option<(Expr, T)> {
        match search.target {
            Target::Read(node) => {
                if reference.node_id() != node || !fits_nesting(ast, search.value, depth) {
                    return None;
                }
                Some((search.value, extra(search)))
            }
            Target::Name(name) => {
                let ref_name = reference.name(ast);
                if ref_name.len() != name.len()
                    || ast.get_utf8(ref_name) != ast.get_utf8(name)
                    || !fits_nesting(ast, search.value, depth)
                {
                    return None;
                }
                Some((search.value, extra(search)))
            }
            Target::Pure => {
                let pure = &mut self.collapse_pure;
                if !pure
                    .reads
                    .get(&reference.node_id())
                    .is_some_and(|(value, _)| fits_nesting(ast, value.value, depth))
                {
                    return None;
                }
                let (value, idx) = pure.reads.remove(&reference.node_id())?;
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
        let ExprData::IdentifierReference(reference) = ast.expr_data(skip_parentheses(ast, expr))
        else {
            return false;
        };
        if !matches!(search.target, Target::Pure) {
            return search.matches_ident(ast, reference) && refuse(search);
        }
        let pure = &mut self.collapse_pure.reads;
        if pure
            .get(&reference.node_id())
            .is_some_and(|(value, _)| refuse(value))
        {
            pure.remove(&reference.node_id());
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
        let several = matches!(search.target, Target::Pure);
        if several && self.collapse_pure.reads.is_empty() {
            return Walk::Clean;
        }
        match ast.expr_data(expr) {
            ExprData::IdentifierReference(reference) => {
                if let Some((value, detach)) = self.found_ident_with(
                    ast,
                    search,
                    reference,
                    self.collapse_depth + 1,
                    |value| {
                        !value.callee
                            || (direct_eval
                                && crate::dynamic::eval_reference(ast, value.value).is_some())
                    },
                ) {
                    prefix_update(ast, search, value);
                    let value = self.move_unnamed(ast, value, flags);
                    let value = self.compress_moved(ast, value, flags);
                    let replacement = if detach {
                        super::unbound_value(ast, ast.span(reference.node_id()), value)
                    } else {
                        value
                    };
                    return Walk::Found(Some(replacement));
                }
                if !search.strict
                    || self.is_clean_read(expr, search.suspends)
                    // A single-use alias here is initialized before the call.
                    || !self.candidates.collapse.alias_calls.is_empty()
                        && self.candidates.flags.is_stable_base(expr.node_id())
                        && self
                            .candidates
                            .collapse
                            .alias_calls
                            .contains_key(&expr.node_id())
                {
                    Walk::Clean
                } else {
                    Walk::Dirty
                }
            }
            ExprData::ParenthesizedExpression(paren) => {
                let inner = skip_parentheses(ast, paren.expression(ast));
                if let ExprData::IdentifierReference(reference) = ast.expr_data(inner)
                    && let Some((value, detach)) = self.found_ident_with(
                        ast,
                        search,
                        reference,
                        self.collapse_depth + 1,
                        |value| {
                            !value.callee
                                || (direct_eval
                                    && crate::dynamic::eval_reference(ast, value.value).is_some())
                        },
                    )
                {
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
                self.walk_compound(
                    ast,
                    search,
                    expr,
                    ExprData::ParenthesizedExpression(paren),
                    flags,
                    several,
                )
            }
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::MetaProperty(_)
            | ExprData::Function(_)
            | ExprData::ArrowFunctionExpression(_) => Walk::Clean,
            data => self.walk_compound(ast, search, expr, data, flags, several),
        }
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
    if matches!(search.target, Target::Name(_))
        && let ExprData::UpdateExpression(update) = ast.expr_data(skip_parentheses(ast, value))
    {
        update.set_prefix(ast, true);
    }
}

/// Whether a statement can hold a value that its later items read: a
/// declaration of more than one name, or a block that the list merges.
#[inline]
fn has_items(ast: &Ast<'_>, statement: Stmt, blocks: bool) -> bool {
    match ast.kind_data(statement.node_id()) {
        NodeKindData::VariableDeclaration(declaration) => declaration.declarators(ast).len() > 1,
        NodeKindData::BlockStatement(_) => blocks,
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
    ) {
        return false;
    }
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
    let mut prefix = list;
    if count < prefix.len() {
        let _ = prefix.split_off(count);
    }
    if !blocks {
        out.extend(prefix.iter().map(|id| ast.get_node_in_sub_range(id)));
        return;
    }
    for id in prefix.iter() {
        let statement = ast.get_node_in_sub_range(id);
        if let NodeKindData::BlockStatement(block) = ast.kind_data(statement.node_id())
            && !statements::declares_lexical(ast, block)
        {
            let body = block.body(ast);
            flatten_prefix(ast, body, body.len(), blocks, out);
        } else {
            out.push(statement);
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
            match ast.kind_data(statement.node_id()) {
                NodeKindData::VariableDeclaration(declaration) => {
                    // Records of hoisted names read the declarators.
                    let range = ast.add_sub_range(items.iter().flatten().map(|item| match *item {
                        Item::Declarator(declarator) => declarator,
                        Item::Expr(_) => unreachable!(),
                    }));
                    declaration.set_declarators(ast, range);
                    if range.is_empty() {
                        buffers.statements[owner] = None;
                    }
                }
                NodeKindData::ExpressionStatement(expression_statement) => {
                    buffers.kept.clear();
                    buffers
                        .kept
                        .extend(items.iter().flatten().map(|item| match *item {
                            Item::Expr(expr) => expr,
                            Item::Declarator(_) => unreachable!(),
                        }));
                    if buffers.kept.is_empty() {
                        buffers.statements[owner] = None;
                    } else {
                        let expression = statements::sequence(ast, &buffers.kept);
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
        buffers.rebuilt.clear();
        buffers
            .rebuilt
            .reserve(prefix_end + buffers.statements.len());
        flatten_prefix(ast, list, prefix_end, blocks, &mut buffers.rebuilt);
        buffers
            .rebuilt
            .extend(buffers.statements.iter().flatten().copied());
        ast.add_sub_range(buffers.rebuilt.iter().copied())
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
        assert_eq!(output, "function f(x,a,b){var y;return use(y=x?a():b()),y}");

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
