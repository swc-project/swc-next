//! Inlines single-return functions, void-body IIFEs, and trivial wrapper
//! functions (`inline`).
//!
//! Replaces a direct call to an eligible function expression, single-use
//! function moved by `reduce_funcs`, or trivial multi-call wrapper with its
//! body expression when each parameter can be safely substituted.
//!
//! ```js
//! // Before
//! (function (a) { return a.b; })(c);
//!
//! // After
//! c.b;
//! ```

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrayPattern, ArrowFunctionBody, ArrowFunctionBodyData,
    ArrowFunctionExpression, AssignmentOperator, AssignmentTarget, AssignmentTargetData, Ast,
    BindingIdentifier, BindingPattern, BindingPatternData, CallExpression, Class, ClassElement,
    ClassElementData, Decl, DeclData, Decorator, Expr, ExprData, ForStatementInit,
    ForStatementInitData, ForStatementLeftData, FormalParameter, FormalParameterItem,
    FormalParameterItemData, FormalParameterKind, FormalParameterPattern,
    FormalParameterPatternData, FormalParameters, Function, FunctionBody, FunctionType,
    IdentifierReference, JsxAttributeItemData, JsxAttributeValueData, JsxChild, JsxChildData,
    JsxElement, JsxExpression, JsxExpressionData, MetaProperty, NodeId, NodeKindData,
    ObjectPattern, ObjectPropertyKind, ObjectPropertyKindData, PropertyKey, PropertyKeyData,
    ScopeId, SimpleAssignmentTarget, SimpleAssignmentTargetData, Span, StaticBlock, Stmt, StmtData,
    SubRange, Super, SymbolId, ThisExpression, UnaryOperator, VariableDeclaration, Visit,
    VisitWith,
};
use swc_next_ecma_semantic::{NameResolution, Semantic, scope::ScopeKind};

use super::{
    Compressor,
    booleans::{Flags, KEPT_MEMBER, NAMING_POSITION, REFERENCE_POSITION, TYPEOF_MEMBER},
    reduce::{self, Declarations, Reduction, collect_callable},
    undefined,
    value::{Value, skip_parentheses},
};
use crate::{dynamic::DynamicScopes, id_set::IdSet};

/// The parameters whose reads an inlined call can replace, decided before
/// the traversal.
#[derive(Default)]
pub(super) struct Inline {
    /// The only read of each parameter that is read at most once and that
    /// nothing writes, by binding node. `None` for an unused parameter.
    reads: FxHashMap<NodeId, Option<Read>>,
    /// The two reads of each parameter that is read twice and that nothing
    /// writes, by binding node. A rewrite can remove one of them, as in
    /// `a === null || a === void 0` to `a == null` and `a ? a : b` to
    /// `a || b`, which leaves the other one, or both can be substituted when
    /// the argument is stable or a small constant.
    pairs: FxHashMap<NodeId, (Read, Read)>,
    /// Three or more reads of a parameter that nothing writes, by binding
    /// node, as a range of `many_reads`. Only allocated when a parameter has
    /// more than two reads.
    many: FxHashMap<NodeId, (u32, u32)>,
    /// The reads that the ranges in `many` index, one list after another.
    many_reads: Vec<Read>,
    /// Lazily populated reverse index from each tracked parameter read node to
    /// `(binding, nested)`, built on the first `record_cloned_read` call.
    read_to_binding: Option<FxHashMap<NodeId, (NodeId, bool)>>,
    /// Calls that initialize a variable with the function that they return,
    /// as in `var a = (function () { return function () {}; })()`. The
    /// analysis does not see a function there, so `reduce_funcs` would move
    /// it only on a second pass.
    kept: IdSet<NodeId>,
    /// Reads that `collapse_vars` would target outside a function, and
    /// uses that a function would move to; see
    /// `Reduction::nested_collapse_reads` and `MovedFunctions::nested_uses`.
    blocked: IdSet<NodeId>,
    /// Enclosing execution container of each `blocked` read's declaration, or
    /// `None` when the read is unconditionally blocked.
    blocked_containers: FxHashMap<NodeId, Option<NodeId>>,
    /// Whether `blocked` contains at least one read.
    has_blocked: bool,
}

/// The read of a parameter.
#[derive(Clone, Copy)]
struct Read {
    node: NodeId,
    /// Whether the read is in a nested function that is inlined first; see
    /// `runs_later`. If that function stays, it can declare a name that a
    /// moved read would take, so only a constant moves there; see
    /// `runs_later_in`.
    nested: bool,
}

impl Inline {
    /// Registers `cloned` as an additional read of the same parameter when a
    /// rewrite duplicates `original`.
    pub(super) fn record_cloned_read(&mut self, original: NodeId, cloned: NodeId) {
        if self.reads.is_empty() && self.pairs.is_empty() && self.many.is_empty() {
            return;
        }
        let reverse = self.read_to_binding.get_or_insert_with(|| {
            let mut map = FxHashMap::with_capacity_and_hasher(
                self.reads.len() + self.pairs.len() * 2 + self.many_reads.len(),
                Default::default(),
            );
            for (&binding, &read) in &self.reads {
                if let Some(read) = read {
                    map.insert(read.node, (binding, read.nested));
                }
            }
            for (&binding, &(r1, r2)) in &self.pairs {
                map.insert(r1.node, (binding, r1.nested));
                map.insert(r2.node, (binding, r2.nested));
            }
            for (&binding, &(start, end)) in &self.many {
                for &read in &self.many_reads[start as usize..end as usize] {
                    map.insert(read.node, (binding, read.nested));
                }
            }
            map
        });
        let Some(&(binding, nested)) = reverse.get(&original) else {
            return;
        };
        reverse.insert(cloned, (binding, nested));
        let added = Read {
            node: cloned,
            nested,
        };
        if let Some(Some(orig)) = self.reads.remove(&binding) {
            self.pairs.insert(binding, (orig, added));
        } else if let Some((r1, r2)) = self.pairs.remove(&binding) {
            let start = self.many_reads.len() as u32;
            self.many_reads.extend([r1, r2, added]);
            self.many
                .insert(binding, (start, self.many_reads.len() as u32));
        } else if let Some(range) = self.many.get_mut(&binding) {
            let (start, end) = (range.0 as usize, range.1 as usize);
            // Only the last range can grow in place; move any other
            // range to the end of the list first.
            if end != self.many_reads.len() {
                range.0 = self.many_reads.len() as u32;
                self.many_reads.extend_from_within(start..end);
            }
            self.many_reads.push(added);
            range.1 = self.many_reads.len() as u32;
        }
    }

    /// Propagates blocked-read status when a rewrite clones `original` into
    /// `cloned`.
    pub(super) fn record_cloned_blocked(&mut self, original: NodeId, cloned: NodeId) {
        if self.blocked.contains(original) {
            self.blocked.insert(cloned);
            if let Some(&container) = self.blocked_containers.get(&original) {
                self.blocked_containers.insert(cloned, container);
            }
        }
    }

    /// Finds the parameters of function expressions and arrow functions,
    /// and of the function declarations that `reduce_funcs` can move.
    pub(super) fn build(
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        dynamic: &DynamicScopes,
        not_read_only: &IdSet<SymbolId>,
        declarations: &Declarations,
        reduction: &Reduction,
        unused: &IdSet<NodeId>,
    ) -> Self {
        let mut inline = Self::default();
        let blocked_len = reduction.nested_collapse_reads.len() + reduction.moved.nested_uses.len();
        if blocked_len > 0 {
            inline.blocked_containers.reserve(blocked_len);
            for &(node, container) in reduction
                .nested_collapse_reads
                .iter()
                .chain(&reduction.moved.nested_uses)
            {
                inline.blocked.insert(node);
                inline
                    .blocked_containers
                    .entry(node)
                    .and_modify(|existing| {
                        if *existing != container {
                            *existing = None;
                        }
                    })
                    .or_insert(container);
            }
        }
        inline.has_blocked = !inline.blocked.is_empty();
        // Functions that are called where they are written and only return
        // a value, which are inlined before the calls around them.
        let mut transparent = TransparentCache::default();
        for &call in &declarations.iife_inits {
            let callee = skip_parentheses(ast, call.callee(ast));
            if let Some(value) = quick_returned_value(ast, callee)
                && matches!(
                    ast.expr_data(skip_parentheses(ast, value)),
                    ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
                )
                && inlinable(ast, callee).is_some()
            {
                inline.kept.insert(call.node_id());
            }
        }
        let mut candidates = Vec::with_capacity(
            declarations.iife_calls.len()
                + declarations.inline_candidates.len()
                + reduction.moved.uses.len()
                + reduction.collapse_functions.len(),
        );
        for iife in &declarations.iife_calls {
            candidates.push(iife.function);
            if !iife.call.optional(ast) {
                transparent.insert_iife(iife.function);
            }
        }
        candidates.extend_from_slice(&declarations.inline_candidates);
        candidates.extend_from_slice(&reduction.collapse_functions);
        for &expr in reduction.moved.uses.values() {
            collect_callable(ast, expr, &mut candidates);
        }
        if candidates.is_empty() {
            return inline;
        }
        // Sort by NodeId so deduplication avoids an IdSet and all AST/semantic
        // lookups run in sequential memory order (moved.uses is a hash map).
        candidates.sort_unstable();
        candidates.dedup();
        let has_dynamic = !dynamic.is_empty();
        if candidates.len() > 64 {
            let est = candidates.len() / 2;
            inline.reads.reserve(est);
            inline.pairs.reserve(est / 2);
            inline.many.reserve(est / 2);
            inline.many_reads.reserve(est * 4);
        }
        for node in candidates {
            let (params, body_to_check) = match ast.kind_data(node) {
                NodeKindData::Function(function) => {
                    if function.generator(ast)
                        || function.r#async(ast)
                        || reduction.moved.recursive.contains(node)
                        || function.function_type(ast) == FunctionType::FunctionDeclaration
                            && !reduction.moved.declarations.contains(node)
                    {
                        continue;
                    }
                    (function.params(ast), Some(function.body(ast)))
                }
                NodeKindData::ArrowFunctionExpression(arrow) => {
                    if arrow.r#async(ast) {
                        continue;
                    }
                    let body = match ast.arrow_function_body_data(arrow.body(ast)) {
                        ArrowFunctionBodyData::FunctionBody(body) => Some(body),
                        ArrowFunctionBodyData::Expr(_) => None,
                    };
                    (arrow.params(ast), body)
                }
                _ => continue,
            };
            let items = params.items(ast);
            if items.is_empty()
                || params.kind(ast) == FormalParameterKind::UniqueFormalParameters
                || params.rest(ast).is_some()
            {
                continue;
            }
            if let Some(body) = body_to_check
                && !may_inline_body(ast, body, reduction, unused)
            {
                continue;
            }
            let Some(scope_id) = semantic.scope_of(node) else {
                continue;
            };
            let scope = semantic.scope(scope_id);
            if scope.kind != ScopeKind::Function || (has_dynamic && dynamic.is_visible(scope_id)) {
                continue;
            }
            let body_scope = scope.function_body;
            for id in items.iter() {
                let item = ast.get_node_in_sub_range(id);
                let Some(result) = parameter_read(
                    ast,
                    semantic,
                    not_read_only,
                    reduction,
                    &declarations.deleted,
                    &mut transparent,
                    item,
                    scope_id,
                    body_scope,
                    &mut inline.many_reads,
                ) else {
                    continue;
                };
                match result {
                    (binding, Reads::One(read)) => {
                        inline.reads.insert(binding, read);
                    }
                    (binding, Reads::Pair(first, second)) => {
                        inline.pairs.insert(binding, (first, second));
                    }
                    (binding, Reads::Many(start, end)) => {
                        inline.many.insert(binding, (start, end));
                    }
                }
            }
        }
        inline
    }
}

/// Lazily evaluates `inlinable_body` for non-optional IIFE callees only when a
/// parameter read of an enclosing function actually occurs inside that IIFE.
#[derive(Default)]
struct TransparentCache {
    has_iifes: bool,
    iifes: IdSet<NodeId>,
    checked: IdSet<NodeId>,
    yes: IdSet<NodeId>,
}

impl TransparentCache {
    #[inline]
    fn insert_iife(&mut self, node: NodeId) {
        self.has_iifes = true;
        self.iifes.insert(node);
    }

    #[inline]
    fn is_transparent(&mut self, ast: &Ast<'_>, node: NodeId) -> bool {
        if !self.has_iifes || !self.iifes.contains(node) {
            return false;
        }
        if !self.checked.insert(node) {
            return self.yes.contains(node);
        }
        let callee = match ast.kind_data(node) {
            NodeKindData::Function(f) => Expr::Function(f),
            NodeKindData::ArrowFunctionExpression(a) => Expr::ArrowFunctionExpression(a),
            _ => return false,
        };
        if inlinable_body(ast, callee).is_some() {
            self.yes.insert(node);
            true
        } else {
            false
        }
    }
}

/// The reads of a parameter.
enum Reads {
    /// The only read, or `None` for an unused parameter.
    One(Option<Read>),
    /// Two reads, in source order.
    Pair(Read, Read),
    /// Three or more reads, in source order, as a range of the list that
    /// `parameter_read` appends them to.
    Many(u32, u32),
}

/// The surviving reads of a parameter after traversal rewrites.
enum SurvivingReads {
    None,
    One(Read),
    Pair([Read; 2]),
    Many(Vec<Read>),
}

impl SurvivingReads {
    fn as_slice(&self) -> &[Read] {
        match self {
            Self::None => &[],
            Self::One(read) => std::slice::from_ref(read),
            Self::Pair(pair) => pair,
            Self::Many(reads) => reads,
        }
    }
}

/// The binding of a parameter that is read outside nested functions and
/// classes, is never written, and is never the operand of `delete`, with its
/// live reads.
///
/// The caller already verified `!dynamic.is_visible(function)`; because
/// `DynamicScopes::visible` is upward-closed, no parameter declaration inside
/// `function` can be visible to dynamic lookup either.
#[expect(clippy::too_many_arguments)]
fn parameter_read(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    not_read_only: &IdSet<SymbolId>,
    reduction: &Reduction,
    deleted: &IdSet<NodeId>,
    transparent: &mut TransparentCache,
    item: FormalParameterItem,
    function: ScopeId,
    body_scope: Option<ScopeId>,
    many_reads: &mut Vec<Read>,
) -> Option<(NodeId, Reads)> {
    let FormalParameterItemData::FormalParameter(parameter) = ast.formal_parameter_item_data(item)
    else {
        return None;
    };
    if parameter.initializer(ast).is_some() {
        return None;
    }
    let FormalParameterPatternData::BindingIdentifier(binding) =
        ast.formal_parameter_pattern_data(parameter.pattern(ast))
    else {
        return None;
    };
    let symbol = semantic.symbol_of(binding.node_id())?;
    // Every use must be a read, also in code that the traversal removes,
    // where a write would still run until then.
    if not_read_only.contains(symbol) {
        return None;
    }
    // A value in place of `__proto__` in `{ __proto__ }` sets the prototype.
    let sym_name = semantic.symbol(symbol).name;
    if sym_name.len() == 9 && ast.get_wtf8(sym_name).as_bytes() == b"__proto__" {
        return None;
    }
    if semantic.declarations(symbol).len() != 1 {
        return None;
    }
    let mut last_scope = function;
    let mut last_nested = false;
    let mut read = |(id, is_aliased): (_, bool)| {
        let reference = semantic.reference(id);
        if !reference.flags.is_read_only()
            || (!is_aliased && reference.resolution() != NameResolution::Resolved(symbol))
            || deleted.contains(reference.node)
        {
            return None;
        }
        let nested = if reference.scope == last_scope {
            last_nested
        } else {
            let nested = read_nesting(
                ast,
                semantic,
                transparent,
                reference.scope,
                function,
                body_scope,
            )?;
            last_scope = reference.scope;
            last_nested = nested;
            nested
        };
        Some(Read {
            node: reference.node,
            nested,
        })
    };
    let reads = if reduction.alias_targets.contains(symbol) {
        let mut uses = reduction.post_alias_live_uses(semantic, symbol);
        match (uses.next(), uses.next(), uses.next()) {
            (None, _, _) => Reads::One(None),
            (Some(first), None, _) => Reads::One(Some(read(first)?)),
            (Some(first), Some(second), None) => Reads::Pair(read(first)?, read(second)?),
            (Some(first), Some(second), Some(third)) => {
                let start = many_reads.len();
                for item in [first, second, third].into_iter().chain(uses) {
                    let Some(read) = read(item) else {
                        many_reads.truncate(start);
                        return None;
                    };
                    many_reads.push(read);
                }
                Reads::Many(start as u32, many_reads.len() as u32)
            }
        }
    } else {
        let live_count = reduction.live_use_count(semantic, symbol);
        if live_count == 0 {
            return Some((binding.node_id(), Reads::One(None)));
        }
        let uses_slice = semantic.uses(symbol);
        if live_count == uses_slice.len() {
            match uses_slice {
                [] => Reads::One(None),
                &[first] => Reads::One(Some(read((first, false))?)),
                &[first, second] => Reads::Pair(read((first, false))?, read((second, false))?),
                many => {
                    let start = many_reads.len();
                    many_reads.reserve(many.len());
                    for &id in many {
                        let Some(read) = read((id, false)) else {
                            many_reads.truncate(start);
                            return None;
                        };
                        many_reads.push(read);
                    }
                    Reads::Many(start as u32, many_reads.len() as u32)
                }
            }
        } else {
            let mut uses = reduction.live_uses(semantic, symbol);
            match (uses.next(), uses.next(), uses.next()) {
                (None, _, _) => Reads::One(None),
                (Some(first), None, _) => Reads::One(Some(read((first, false))?)),
                (Some(first), Some(second), None) => {
                    Reads::Pair(read((first, false))?, read((second, false))?)
                }
                (Some(first), Some(second), Some(third)) => {
                    let start = many_reads.len();
                    many_reads.reserve(live_count);
                    for id in [first, second, third].into_iter().chain(uses) {
                        let Some(read) = read((id, false)) else {
                            many_reads.truncate(start);
                            return None;
                        };
                        many_reads.push(read);
                    }
                    Reads::Many(start as u32, many_reads.len() as u32)
                }
            }
        }
    };
    Some((binding.node_id(), reads))
}

/// Checks whether `scope` runs synchronously inside `function` (at most inside
/// functions in `transparent`, which are inlined first). Returns `None` if it
/// is in a class, class static block, or non-transparent nested function;
/// otherwise returns `Some(nested)`, where `nested` tells whether it crossed a
/// transparent function.
#[inline]
fn read_nesting(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    transparent: &mut TransparentCache,
    scope: ScopeId,
    function: ScopeId,
    body_scope: Option<ScopeId>,
) -> Option<bool> {
    if scope == function || body_scope == Some(scope) {
        return Some(false);
    }
    let mut nested = false;
    let mut ancestor = Some(scope);
    while let Some(id) = ancestor {
        if id == function {
            return Some(nested);
        }
        let scope = semantic.scope(id);
        match scope.kind {
            ScopeKind::StaticBlock | ScopeKind::Class => return None,
            ScopeKind::Function => {
                if !transparent.is_transparent(ast, scope.node) {
                    return None;
                }
                nested = true;
            }
            _ => {}
        }
        ancestor = scope.parent;
    }
    None
}

/// Whether `var_decl` has a declarator guaranteed to survive compression when
/// reached unconditionally at the top level of a function body.
fn var_decl_is_kept(
    ast: &Ast<'_>,
    var_decl: VariableDeclaration,
    reduction: &Reduction,
    unused: &IdSet<NodeId>,
) -> bool {
    for slot in var_decl.declarators(ast).iter() {
        let declarator = ast.get_node_in_sub_range(slot);
        let BindingPatternData::BindingIdentifier(binding) =
            ast.binding_pattern_data(declarator.id(ast))
        else {
            // Destructuring declarators are never removed or collapsed when
            // reached unconditionally.
            return true;
        };
        let id = binding.node_id();
        if !reduction.removed.contains(id)
            && !reduction.extracted.contains(id)
            && !reduction.moved.declarators.contains(id)
            && !reduction.constant_bindings.contains(id)
            && !unused.contains(id)
            && !reduction.collapse_reads.contains_key(&id)
            && !reduction.collapse_pairs.contains_key(&id)
            && !reduction.single_writes.has_declarator(declarator.node_id())
        {
            return true;
        }
    }
    false
}

/// Whether `decl` is guaranteed to remain as a declaration statement after
/// compression when reached unconditionally before any control-flow statement,
/// preventing an enclosing function body from collapsing to a single `return`,
/// expression, or empty statement.
fn declaration_is_kept(
    ast: &Ast<'_>,
    decl: Decl,
    reduction: &Reduction,
    unused: &IdSet<NodeId>,
) -> bool {
    match ast.decl_data(decl) {
        DeclData::Function(function) => function.id(ast).is_some_and(|binding| {
            let id = binding.node_id();
            !reduction.moved.declarations.contains(function.node_id())
                && !reduction.functions.contains(id)
                && !reduction.removed.contains(id)
                && !reduction.extracted.contains(id)
                && !unused.contains(id)
        }),
        DeclData::Class(class) => class.id(ast).is_some_and(|binding| {
            let id = binding.node_id();
            !reduction.moved.declarations.contains(class.node_id())
                && !reduction.classes.contains(id)
                && !reduction.removed.contains(id)
                && !reduction.extracted.contains(id)
                && !unused.contains(id)
        }),
        DeclData::VariableDeclaration(var_decl) => {
            var_decl_is_kept(ast, var_decl, reduction, unused)
        }
        _ => false,
    }
}

/// Whether `body` could compress into a single `return <expr>;`, a single
/// expression statement, or an empty body.
fn may_inline_body(
    ast: &Ast<'_>,
    body: FunctionBody,
    reduction: &Reduction,
    unused: &IdSet<NodeId>,
) -> bool {
    if !body.directives(ast).is_empty() {
        return false;
    }
    let statements = body.body(ast);
    match statements.len() {
        0 => true,
        1 => {
            let stmt = statements.get_node(ast, 0).unwrap();
            match ast.stmt_data(stmt) {
                StmtData::ReturnStatement(_)
                | StmtData::ExpressionStatement(_)
                | StmtData::EmptyStatement(_)
                | StmtData::BreakStatement(_) => true,
                StmtData::Declaration(decl) => {
                    reduction.unreachable.contains(stmt.node_id())
                        || !declaration_is_kept(ast, decl, reduction, unused)
                }
                StmtData::TryStatement(_)
                | StmtData::ThrowStatement(_)
                | StmtData::WithStatement(_)
                | StmtData::LabeledStatement(_)
                | StmtData::ForInStatement(_)
                | StmtData::ForOfStatement(_) => false,
                _ => {
                    block_may_return_only_value(ast, statements)
                        || block_may_collapse_to_void(ast, statements)
                }
            }
        }
        _ => block_may_inline(ast, statements, reduction, unused),
    }
}

/// Single-pass check combining `block_may_return_only_value` and
/// `block_may_collapse_to_void`, while also rejecting bodies that start with a
/// kept unconditional declaration before any control-flow statement.
fn block_may_inline(
    ast: &Ast<'_>,
    statements: SubRange<Stmt>,
    reduction: &Reduction,
    unused: &IdSet<NodeId>,
) -> bool {
    let mut unconditional = true;
    let mut may_void = true;
    let mut iter = statements.iter();
    while let Some(id) = iter.next() {
        let stmt = ast.get_node_in_sub_range(id);
        match ast.stmt_data(stmt) {
            StmtData::Declaration(decl) => {
                if unconditional
                    && !reduction.unreachable.contains(stmt.node_id())
                    && declaration_is_kept(ast, decl, reduction, unused)
                {
                    return false;
                }
            }
            StmtData::ExpressionStatement(_) | StmtData::EmptyStatement(_) => {}
            StmtData::ReturnStatement(ret) => {
                if ret.argument(ast).is_some() {
                    return true;
                }
                return may_void
                    && iter.all(|rest_id| {
                        stmt_may_collapse_to_void_in_block(ast, ast.get_node_in_sub_range(rest_id))
                    });
            }
            StmtData::BreakStatement(_) => {
                unconditional = false;
            }
            StmtData::BlockStatement(block) => {
                unconditional = false;
                let inner = block.body(ast);
                if block_may_return_only_value(ast, inner) {
                    return true;
                }
                if may_void && !block_may_collapse_to_void(ast, inner) {
                    may_void = false;
                }
            }
            StmtData::IfStatement(if_stmt) => {
                unconditional = false;
                let cons = if_stmt.consequent(ast);
                let alt = if_stmt.alternate(ast);
                if contains_return_value(ast, cons)
                    || alt.is_some_and(|alt| contains_return_value(ast, alt))
                {
                    return true;
                }
                if may_void
                    && (!stmt_may_collapse_to_void(ast, cons)
                        || alt.is_some_and(|alt| !stmt_may_collapse_to_void(ast, alt)))
                {
                    may_void = false;
                }
            }
            StmtData::DoWhileStatement(s) => {
                unconditional = false;
                if contains_return_value(ast, s.body(ast)) {
                    return true;
                }
                may_void = false;
            }
            StmtData::ForStatement(s) => {
                unconditional = false;
                if contains_return_value(ast, s.body(ast)) {
                    return true;
                }
                may_void = false;
            }
            StmtData::WhileStatement(s) => {
                unconditional = false;
                if contains_return_value(ast, s.body(ast)) {
                    return true;
                }
                may_void = false;
            }
            StmtData::SwitchStatement(sw) => {
                unconditional = false;
                if sw.cases(ast).iter().any(|case_id| {
                    block_may_return_only_value(
                        ast,
                        ast.get_node_in_sub_range(case_id).consequent(ast),
                    )
                }) {
                    return true;
                }
                if may_void
                    && sw.cases(ast).iter().any(|case_id| {
                        !block_may_collapse_to_void(
                            ast,
                            ast.get_node_in_sub_range(case_id).consequent(ast),
                        )
                    })
                {
                    may_void = false;
                }
            }
            StmtData::TryStatement(_)
            | StmtData::ThrowStatement(_)
            | StmtData::WithStatement(_)
            | StmtData::LabeledStatement(_)
            | StmtData::ForInStatement(_)
            | StmtData::ForOfStatement(_) => return false,
            _ => {
                unconditional = false;
                may_void = false;
            }
        }
    }
    may_void
}

fn stmt_may_collapse_to_void_in_block(ast: &Ast<'_>, statement: Stmt) -> bool {
    match ast.stmt_data(statement) {
        StmtData::BlockStatement(block) => block_may_collapse_to_void(ast, block.body(ast)),
        StmtData::IfStatement(if_stmt) => {
            stmt_may_collapse_to_void(ast, if_stmt.consequent(ast))
                && if_stmt
                    .alternate(ast)
                    .is_none_or(|alt| stmt_may_collapse_to_void(ast, alt))
        }
        StmtData::SwitchStatement(sw) => sw.cases(ast).iter().all(|id| {
            block_may_collapse_to_void(ast, ast.get_node_in_sub_range(id).consequent(ast))
        }),
        StmtData::ExpressionStatement(_)
        | StmtData::EmptyStatement(_)
        | StmtData::ReturnStatement(_)
        | StmtData::BreakStatement(_)
        | StmtData::Declaration(_) => true,
        _ => false,
    }
}

fn block_may_collapse_to_void(ast: &Ast<'_>, statements: SubRange<Stmt>) -> bool {
    for id in statements.iter() {
        match ast.stmt_data(ast.get_node_in_sub_range(id)) {
            StmtData::BlockStatement(block) => {
                if !block_may_collapse_to_void(ast, block.body(ast)) {
                    return false;
                }
            }
            StmtData::IfStatement(if_stmt) => {
                if !stmt_may_collapse_to_void(ast, if_stmt.consequent(ast))
                    || if_stmt
                        .alternate(ast)
                        .is_some_and(|alt| !stmt_may_collapse_to_void(ast, alt))
                {
                    return false;
                }
            }
            StmtData::SwitchStatement(sw) => {
                if sw.cases(ast).iter().any(|id| {
                    !block_may_collapse_to_void(ast, ast.get_node_in_sub_range(id).consequent(ast))
                }) {
                    return false;
                }
            }
            StmtData::ExpressionStatement(_)
            | StmtData::EmptyStatement(_)
            | StmtData::ReturnStatement(_)
            | StmtData::BreakStatement(_)
            | StmtData::Declaration(_) => {}
            _ => return false,
        }
    }
    true
}

fn stmt_may_collapse_to_void(ast: &Ast<'_>, statement: Stmt) -> bool {
    match ast.stmt_data(statement) {
        StmtData::BlockStatement(block) => block_may_collapse_to_void(ast, block.body(ast)),
        StmtData::IfStatement(if_stmt) => {
            stmt_may_collapse_to_void(ast, if_stmt.consequent(ast))
                && if_stmt
                    .alternate(ast)
                    .is_none_or(|alt| stmt_may_collapse_to_void(ast, alt))
        }
        StmtData::SwitchStatement(sw) => sw.cases(ast).iter().all(|id| {
            block_may_collapse_to_void(ast, ast.get_node_in_sub_range(id).consequent(ast))
        }),
        StmtData::ExpressionStatement(_)
        | StmtData::EmptyStatement(_)
        | StmtData::ReturnStatement(_)
        | StmtData::BreakStatement(_) => true,
        _ => false,
    }
}

fn block_may_return_only_value(ast: &Ast<'_>, statements: SubRange<Stmt>) -> bool {
    for id in statements.iter() {
        match ast.stmt_data(ast.get_node_in_sub_range(id)) {
            StmtData::ReturnStatement(ret) => return ret.argument(ast).is_some(),
            StmtData::BlockStatement(block) => {
                if block_may_return_only_value(ast, block.body(ast)) {
                    return true;
                }
            }
            StmtData::IfStatement(if_stmt) => {
                if contains_return_value(ast, if_stmt.consequent(ast))
                    || if_stmt
                        .alternate(ast)
                        .is_some_and(|alt| contains_return_value(ast, alt))
                {
                    return true;
                }
            }
            StmtData::DoWhileStatement(stmt) => {
                if contains_return_value(ast, stmt.body(ast)) {
                    return true;
                }
            }
            StmtData::ForStatement(stmt) => {
                if contains_return_value(ast, stmt.body(ast)) {
                    return true;
                }
            }
            StmtData::WhileStatement(stmt) => {
                if contains_return_value(ast, stmt.body(ast)) {
                    return true;
                }
            }
            StmtData::SwitchStatement(sw) => {
                if sw.cases(ast).iter().any(|id| {
                    block_may_return_only_value(ast, ast.get_node_in_sub_range(id).consequent(ast))
                }) {
                    return true;
                }
            }
            StmtData::TryStatement(_)
            | StmtData::ThrowStatement(_)
            | StmtData::WithStatement(_)
            | StmtData::LabeledStatement(_)
            | StmtData::ForInStatement(_)
            | StmtData::ForOfStatement(_) => return false,
            _ => {}
        }
    }
    false
}

fn contains_return_value(ast: &Ast<'_>, statement: Stmt) -> bool {
    match ast.stmt_data(statement) {
        StmtData::ReturnStatement(ret) => ret.argument(ast).is_some(),
        StmtData::BlockStatement(block) => block
            .body(ast)
            .iter()
            .any(|id| contains_return_value(ast, ast.get_node_in_sub_range(id))),
        StmtData::IfStatement(if_stmt) => {
            contains_return_value(ast, if_stmt.consequent(ast))
                || if_stmt
                    .alternate(ast)
                    .is_some_and(|alt| contains_return_value(ast, alt))
        }
        StmtData::DoWhileStatement(stmt) => contains_return_value(ast, stmt.body(ast)),
        StmtData::ForStatement(stmt) => contains_return_value(ast, stmt.body(ast)),
        StmtData::WhileStatement(stmt) => contains_return_value(ast, stmt.body(ast)),
        StmtData::SwitchStatement(sw) => sw.cases(ast).iter().any(|id| {
            ast.get_node_in_sub_range(id)
                .consequent(ast)
                .iter()
                .any(|stmt_id| contains_return_value(ast, ast.get_node_in_sub_range(stmt_id)))
        }),
        _ => false,
    }
}

/// Outcome of a single-step inlinable function body.
enum InlinedBody {
    /// Body evaluates and returns `expr`.
    Value(Expr),
    /// Body evaluates `expr` and implicitly returns `undefined`.
    VoidExpr(Expr),
    /// Body does nothing and returns `undefined`.
    Empty,
}

fn body_outcome(ast: &Ast<'_>, body: FunctionBody) -> Option<InlinedBody> {
    if !body.directives(ast).is_empty() {
        return None;
    }
    let statements = body.body(ast);
    match statements.len() {
        0 => Some(InlinedBody::Empty),
        1 => match ast.stmt_data(statements.get_node(ast, 0)?) {
            StmtData::ReturnStatement(statement) => match statement.argument(ast) {
                Some(expr) => Some(InlinedBody::Value(expr)),
                None => Some(InlinedBody::Empty),
            },
            StmtData::ExpressionStatement(statement) => {
                Some(InlinedBody::VoidExpr(statement.expression(ast)))
            }
            StmtData::EmptyStatement(_) => Some(InlinedBody::Empty),
            _ => None,
        },
        _ => None,
    }
}

/// Cheap O(1) pre-filter for `inlinable_body`: extracts the parameters, body
/// outcome, and whether the callee is an arrow function without walking the
/// body for function context or forbidden names.
fn quick_inlinable_body(
    ast: &Ast<'_>,
    callee: Expr,
) -> Option<(FormalParameters, InlinedBody, bool)> {
    match ast.expr_data(callee) {
        ExprData::Function(function)
            if function.id(ast).is_none() && !function.generator(ast) && !function.r#async(ast) =>
        {
            let body = body_outcome(ast, function.body(ast))?;
            Some((function.params(ast), body, false))
        }
        ExprData::ArrowFunctionExpression(arrow) if !arrow.r#async(ast) => {
            let body = match ast.arrow_function_body_data(arrow.body(ast)) {
                ArrowFunctionBodyData::Expr(value) => InlinedBody::Value(value),
                ArrowFunctionBodyData::FunctionBody(body) => body_outcome(ast, body)?,
            };
            Some((arrow.params(ast), body, true))
        }
        _ => None,
    }
}

/// Checks whether a callee whose shape passed `quick_inlinable_body` uses
/// disallowed function context (`this`/`arguments`/`super`/`new.target`),
/// direct `eval`, or `await`/`yield` in its parameters or `value_expr`, in a
/// single traversal.
fn has_disallowed_inline_body(
    ast: &Ast<'_>,
    callee: Expr,
    params: FormalParameters,
    value_expr: Option<Expr>,
) -> bool {
    match ast.expr_data(callee) {
        ExprData::Function(function) => {
            let mut finder = InlineContext {
                ast,
                root: function.node_id(),
                own_context: true,
                found: false,
            };
            params.visit_with(&mut finder);
            if finder.found {
                return true;
            }
            if let Some(value) = value_expr {
                value.visit_with(&mut finder);
            }
            finder.found
        }
        ExprData::ArrowFunctionExpression(_) => {
            let mut finder = Names { ast, found: false };
            params.visit_with(&mut finder);
            if finder.found {
                return true;
            }
            if let Some(value) = value_expr {
                value.visit_with(&mut finder);
            }
            finder.found
        }
        _ => true,
    }
}

/// The parameters and body outcome of a callee that `inline_call` can inline,
/// including void-returning single-expression and empty bodies.
fn inlinable_body(ast: &Ast<'_>, callee: Expr) -> Option<(FormalParameters, InlinedBody)> {
    let (params, body, _) = quick_inlinable_body(ast, callee)?;
    let value_expr = match body {
        InlinedBody::Value(expr) | InlinedBody::VoidExpr(expr) => Some(expr),
        InlinedBody::Empty => None,
    };
    (!has_disallowed_inline_body(ast, callee, params, value_expr)).then_some((params, body))
}

/// The value that a function body only returns: `a` for `return a;`. A body
/// with a directive or another statement, or `return;`, returns `None`.
pub(super) fn returned_value(ast: &Ast<'_>, body: FunctionBody) -> Option<Expr> {
    let statements = body.body(ast);
    if !body.directives(ast).is_empty() || statements.len() != 1 {
        return None;
    }
    let StmtData::ReturnStatement(statement) = ast.stmt_data(statements.get_node(ast, 0)?) else {
        return None;
    };
    statement.argument(ast)
}

/// The value that an arrow function only returns.
fn arrow_value(ast: &Ast<'_>, arrow: ArrowFunctionExpression) -> Option<Expr> {
    match ast.arrow_function_body_data(arrow.body(ast)) {
        ArrowFunctionBodyData::Expr(value) => Some(value),
        ArrowFunctionBodyData::FunctionBody(body) => returned_value(ast, body),
    }
}

/// Cheap pre-filter for `inlinable` that extracts the returned expression
/// without walking the function body for context or forbidden names.
fn quick_returned_value(ast: &Ast<'_>, callee: Expr) -> Option<Expr> {
    match ast.expr_data(callee) {
        ExprData::Function(function)
            if function.id(ast).is_none() && !function.generator(ast) && !function.r#async(ast) =>
        {
            returned_value(ast, function.body(ast))
        }
        ExprData::ArrowFunctionExpression(arrow) if !arrow.r#async(ast) => arrow_value(ast, arrow),
        _ => None,
    }
}

/// The parameters and the returned value of a callee that can be inlined:
/// a function expression without a name, that is not async or a
/// generator, and that does not read `this`, `arguments`, `super`, or
/// `new.target`, or an arrow function that is not async, which takes these
/// from its surroundings. A function that calls `eval` directly stays, because
/// the call runs in its scope, and so does one that reads the names
/// `await` or `yield`, which are keywords in an async function or a
/// generator.
pub(super) fn inlinable(ast: &Ast<'_>, callee: Expr) -> Option<(FormalParameters, Expr)> {
    match ast.expr_data(callee) {
        ExprData::Function(function) if function.id(ast).is_none() => {
            // `function_value` checks `direct_eval`, `await`, and `yield`
            // together with function context in one walk.
            function_value(ast, function)
        }
        ExprData::ArrowFunctionExpression(arrow) if !arrow.r#async(ast) => {
            let value = arrow_value(ast, arrow)?;
            // A direct `eval` runs in the scope of the function, and `await` and
            // `yield` are keywords in a returned value in an async function or a
            // generator.
            let mut finder = Names { ast, found: false };
            callee.visit_with(&mut finder);
            (!finder.found).then_some((arrow.params(ast), value))
        }
        _ => None,
    }
}

/// The parameters and the returned value of a function that is not async
/// or a generator, that only returns a value, and that does not read
/// `this`, `arguments`, `super`, or `new.target`.
pub(super) fn function_value(
    ast: &Ast<'_>,
    function: Function,
) -> Option<(FormalParameters, Expr)> {
    if function.generator(ast) || function.r#async(ast) {
        return None;
    }
    let value = returned_value(ast, function.body(ast))?;
    if uses_function_context(ast, function) {
        return None;
    }
    Some((function.params(ast), value))
}

pub(super) fn uses_function_context(ast: &Ast<'_>, function: Function) -> bool {
    let mut finder = InlineContext {
        ast,
        root: function.node_id(),
        own_context: true,
        found: false,
    };
    function.visit_with(&mut finder);
    finder.found
}

impl Compressor {
    /// Replaces a call of a function that only returns a value, executes a
    /// single expression, or has an empty body with the corresponding
    /// expression, replacing each parameter read with its argument.
    pub(super) fn inline_call(
        &mut self,
        ast: &mut Ast<'_>,
        call: CallExpression,
        unused: bool,
    ) -> Option<Expr> {
        if call.optional(ast) {
            return None;
        }
        let callee = skip_parentheses(ast, call.callee(ast));
        let (params, body, is_arrow) = quick_inlinable_body(ast, callee)?;
        if params.rest(ast).is_some() || self.candidates.inline.kept.contains(call.node_id()) {
            return None;
        }
        let is_void_or_unused = unused || !matches!(body, InlinedBody::Value(_));
        // Keep `/* @__PURE__ */` calls intact when their result is unused or
        // void so `drop_value` can eliminate the call and its body together.
        if is_void_or_unused && self.candidates.pure_calls.contains(call.node_id()) {
            return None;
        }
        let items = params.items(ast);
        let arguments = call.arguments(ast);
        let arrow_like = is_arrow || (self.options.arrows && self.options.target >= 2015);
        let wrapper_savings: isize = match body {
            InlinedBody::Value(_) => {
                if arrow_like {
                    6
                } else {
                    20
                }
            }
            InlinedBody::VoidExpr(_) | InlinedBody::Empty => {
                if unused && self.options.side_effects {
                    if arrow_like { 8 } else { 14 }
                } else if arrow_like {
                    2
                } else {
                    8
                }
            }
        };
        let value_expr = match body {
            InlinedBody::Value(expr) | InlinedBody::VoidExpr(expr) => Some(expr),
            InlinedBody::Empty => None,
        };
        let mut extra_cost: isize = 0;
        let mut planned: Vec<(SurvivingReads, Option<Expr>)> = Vec::new();
        let mut has_nested_non_const = false;
        let mut total_replacements: usize = 0;
        for index in 0..items.len().max(arguments.len()) {
            let argument = match arguments
                .get_node(ast, index)
                .map(|id| ast.argument_data(id))
            {
                Some(ArgumentData::Expr(argument)) => Some(argument),
                Some(ArgumentData::SpreadElement(_)) => return None,
                None => None,
            };
            let Some(item) = items.get_node(ast, index) else {
                // An argument without a parameter is dropped.
                if argument.is_some_and(|argument| !is_constant(ast, argument)) {
                    return None;
                }
                continue;
            };
            let (binding, reads) = self.parameter_reads(ast, item)?;
            let slice = reads.as_slice();
            if value_expr.is_none() && !slice.is_empty() {
                return None;
            }
            match (argument, slice) {
                (None, []) => {}
                (Some(argument), []) => {
                    if !is_constant(ast, argument) {
                        return None;
                    }
                }
                (None, [_]) => {
                    total_replacements += 1;
                    planned.push((reads, None));
                }
                (Some(argument), &[read]) => {
                    let _ = value_expr?;
                    if !self.is_movable_argument(ast, argument) {
                        return None;
                    }
                    if read.nested && !is_constant(ast, argument) {
                        has_nested_non_const = true;
                    }
                    total_replacements += 1;
                    planned.push((reads, Some(argument)));
                }
                (None, many) => {
                    let count = many.len() as isize;
                    let param_len = ast.get_utf8(binding.name(ast)).len() as isize;
                    let arg_cost = "void 0".len() as isize;
                    extra_cost += count * arg_cost - (count * param_len + param_len);
                    total_replacements += many.len();
                    planned.push((reads, None));
                }
                (Some(argument), many) => {
                    let _ = value_expr?;
                    if !self.is_movable_argument(ast, argument) {
                        return None;
                    }
                    let arg_cost = movable_cost(ast, argument, self.options.booleans)? as isize;
                    let count = many.len() as isize;
                    let param_len = ast.get_utf8(binding.name(ast)).len() as isize;
                    extra_cost += count * arg_cost - (count * param_len + param_len + arg_cost);
                    if !has_nested_non_const
                        && !is_constant(ast, argument)
                        && many.iter().any(|read| read.nested)
                    {
                        has_nested_non_const = true;
                    }
                    total_replacements += many.len();
                    planned.push((reads, Some(argument)));
                }
            }
        }
        if extra_cost > wrapper_savings {
            return None;
        }
        if super::inline::noinline(ast, ast.span(call.node_id())) {
            return None;
        }
        if is_void_or_unused
            && super::effects::pure_arguments(ast, Expr::CallExpression(call)).is_some()
        {
            return None;
        }
        if has_nested_non_const && let Some(value) = value_expr {
            for (reads, argument) in &planned {
                if let Some(argument) = *argument
                    && !is_constant(ast, argument)
                    && reads
                        .as_slice()
                        .iter()
                        .any(|&read| read.nested && runs_later_in(ast, value, read))
                {
                    return None;
                }
            }
        }
        // Check function context, direct `eval`, and `await`/`yield` in one
        // walk only after all cheap eligibility checks pass.
        if has_disallowed_inline_body(ast, callee, params, value_expr) {
            return None;
        }
        let Some(value) = value_expr else {
            return Some(undefined(ast, ast.span(call.node_id())));
        };
        // A value that moves out of its function must not give
        // `collapse_vars` or `reduce_funcs` a read that only a second pass
        // would take, nor fold away or drop a blocked read.
        if self.candidates.inline.has_blocked {
            let has_substitution = !planned.is_empty();
            let has_constant_arg = planned
                .iter()
                .any(|(_, arg)| arg.is_none_or(|expr| is_constant(ast, expr)));
            let mut finder = Blocked {
                ast,
                blocked: &self.candidates.inline.blocked,
                containers: &self.candidates.inline.blocked_containers,
                pure_calls: &self.candidates.pure_calls,
                nesting: &self.nesting,
                inner_nesting: Vec::new(),
                has_constant_arg,
                has_substitution,
                discarded: unused && matches!(body, InlinedBody::Value(_)),
                in_droppable: unused || !matches!(body, InlinedBody::Value(_)),
                in_typeof: false,
                found: false,
            };
            value.visit_with(&mut finder);
            if finder.found {
                return None;
            }
        }
        let substituted = if planned.is_empty() {
            value
        } else {
            let mut replacements =
                FxHashMap::with_capacity_and_hasher(total_replacements, Default::default());
            for (reads, argument) in planned {
                for (index, &read) in reads.as_slice().iter().enumerate() {
                    let expr = match argument {
                        None => undefined(ast, ast.span(read.node)),
                        Some(argument) if index == 0 => argument,
                        Some(argument) => self.clone_movable(ast, argument, ast.span(read.node)),
                    };
                    replacements.insert(read.node, expr);
                }
            }
            let mut substitute = Substitute {
                compressor: self,
                replacements,
            };
            match substitute.walk_expr(ast, value, 0) {
                Subst::Replaced(new) => new,
                Subst::Unchanged | Subst::Mutated => value,
            }
        };
        match body {
            InlinedBody::Value(_) => Some(substituted),
            InlinedBody::VoidExpr(_) => {
                let span = ast.span(call.node_id());
                let inner = if self.options.side_effects {
                    match self.drop_value(ast, substituted) {
                        Some(kept) => kept,
                        None => return Some(undefined(ast, span)),
                    }
                } else {
                    substituted
                };
                Some(Expr::UnaryExpression(ast.unary_expression(
                    span,
                    inner,
                    UnaryOperator::Void,
                )))
            }
            InlinedBody::Empty => unreachable!(),
        }
    }

    /// The surviving reads of a parameter after traversal rewrites, along with
    /// its binding identifier. Returns `None` when the parameter does not
    /// qualify; see `Inline`.
    fn parameter_reads(
        &self,
        ast: &Ast<'_>,
        item: FormalParameterItem,
    ) -> Option<(BindingIdentifier, SurvivingReads)> {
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
        let inline = &self.candidates.inline;
        if let Some(&read) = inline.reads.get(&binding.node_id()) {
            let reads = match read {
                None => SurvivingReads::None,
                Some(read) => SurvivingReads::One(read),
            };
            return Some((binding, reads));
        }
        if let Some(&(first, second)) = inline.pairs.get(&binding.node_id()) {
            let removed = self.removed_reads.borrow();
            let reads = match (removed.contains(first.node), removed.contains(second.node)) {
                (true, true) => SurvivingReads::None,
                (true, false) => SurvivingReads::One(second),
                (false, true) => SurvivingReads::One(first),
                (false, false) => SurvivingReads::Pair([first, second]),
            };
            return Some((binding, reads));
        }
        let &(start, end) = inline.many.get(&binding.node_id())?;
        let list = &inline.many_reads[start as usize..end as usize];
        let removed = self.removed_reads.borrow();
        let kept: Vec<Read> = list
            .iter()
            .copied()
            .filter(|read| !removed.contains(read.node))
            .collect();
        let reads = match kept.as_slice() {
            [] => SurvivingReads::None,
            &[one] => SurvivingReads::One(one),
            &[first, second] => SurvivingReads::Pair([first, second]),
            _ => SurvivingReads::Many(kept),
        };
        Some((binding, reads))
    }

    /// Clones a movable argument (`IdentifierReference` or primitive constant)
    /// into a fresh AST node for the 2nd..Nth substitution sites, preserving
    /// mangled names and analysis flags.
    fn clone_movable(&mut self, ast: &mut Ast<'_>, expr: Expr, span: Span) -> Expr {
        match ast.expr_data(skip_parentheses(ast, expr)) {
            ExprData::IdentifierReference(id) => {
                let name = id.name(ast);
                let cloned = ast.identifier_reference(span, name);
                let orig_id = id.node_id();
                let new_id = cloned.node_id();
                self.candidates.collapse.invalidate_read(orig_id);
                self.candidates.inline.record_cloned_read(orig_id, new_id);
                self.candidates
                    .inline
                    .record_cloned_blocked(orig_id, new_id);
                if self.candidates.pure_reads.contains(orig_id) {
                    self.candidates.pure_reads.insert(new_id);
                }
                if self.candidates.local_references.contains(orig_id) {
                    self.candidates.local_references.insert(new_id);
                }
                if self.candidates.collapse.is_stable(orig_id) {
                    self.candidates.collapse.mark_stable(new_id);
                }
                Expr::IdentifierReference(cloned)
            }
            ExprData::StringLiteral(literal) => {
                Expr::StringLiteral(ast.string_literal(span, literal.value(ast), literal.raw(ast)))
            }
            ExprData::NumericLiteral(literal) => Expr::NumericLiteral(ast.numeric_literal(
                span,
                literal.value(ast),
                literal.raw(ast),
            )),
            ExprData::BigIntLiteral(literal) => {
                Expr::BigIntLiteral(ast.big_int_literal(span, literal.raw(ast)))
            }
            ExprData::BooleanLiteral(literal) => {
                Expr::BooleanLiteral(ast.boolean_literal(span, literal.value(ast)))
            }
            ExprData::NullLiteral(_) => Expr::NullLiteral(ast.null_literal(span)),
            ExprData::UnaryExpression(unary) => {
                let operator = unary.operator(ast);
                let argument = self.clone_movable(ast, unary.argument(ast), span);
                Expr::UnaryExpression(ast.unary_expression(span, argument, operator))
            }
            _ => unreachable!("clone_movable called on non-movable expression"),
        }
    }

    /// Whether `argument` can move into the read of its parameter: its value
    /// and what runs before it cannot change.
    fn is_movable_argument(&self, ast: &Ast<'_>, argument: Expr) -> bool {
        let argument = skip_parentheses(ast, argument);
        match ast.expr_data(argument) {
            ExprData::IdentifierReference(_) => {
                self.candidates.collapse.is_stable(argument.node_id())
            }
            _ => is_constant(ast, argument),
        }
    }
}

/// Approximate printed length of a movable argument (`IdentifierReference` or
/// primitive constant).
fn movable_cost(ast: &Ast<'_>, expr: Expr, booleans: bool) -> Option<usize> {
    let expr = skip_parentheses(ast, expr);
    match ast.expr_data(expr) {
        ExprData::IdentifierReference(id) => Some(ast.get_utf8(id.name(ast)).len()),
        ExprData::BigIntLiteral(literal) => Some(ast.get_utf8(literal.raw(ast)).len()),
        ExprData::UnaryExpression(unary)
            if unary.operator(ast) == UnaryOperator::Negate
                && matches!(
                    ast.expr_data(skip_parentheses(ast, unary.argument(ast))),
                    ExprData::BigIntLiteral(_)
                ) =>
        {
            let ExprData::BigIntLiteral(literal) =
                ast.expr_data(skip_parentheses(ast, unary.argument(ast)))
            else {
                unreachable!()
            };
            Some(1 + ast.get_utf8(literal.raw(ast)).len())
        }
        _ => Value::of(ast, expr).and_then(|value| reduce::cost(value, booleans)),
    }
}

/// Whether `expr` is a primitive literal, `void` or `!` of one, as the
/// `!0` that `booleans` prints for `true`, or a negative number.
fn is_constant(ast: &Ast<'_>, expr: Expr) -> bool {
    match ast.expr_data(skip_parentheses(ast, expr)) {
        ExprData::StringLiteral(_)
        | ExprData::NumericLiteral(_)
        | ExprData::BigIntLiteral(_)
        | ExprData::BooleanLiteral(_)
        | ExprData::NullLiteral(_) => true,
        ExprData::UnaryExpression(unary) => match unary.operator(ast) {
            UnaryOperator::Void | UnaryOperator::LogicalNot => {
                is_constant(ast, unary.argument(ast))
            }
            UnaryOperator::Negate => matches!(
                ast.expr_data(skip_parentheses(ast, unary.argument(ast))),
                ExprData::NumericLiteral(_) | ExprData::BigIntLiteral(_)
            ),
            _ => false,
        },
        _ => false,
    }
}

/// Whether `read` is still in a function or a class in `value`. A nested
/// function that was inlined before has moved its code out.
fn runs_later_in(ast: &Ast<'_>, value: Expr, read: Read) -> bool {
    let mut finder = Nested {
        ast,
        read: read.node,
        nested: true,
    };
    value.visit_with(&mut finder);
    finder.nested
}

/// Finds whether a read is in a function or a class, or is missing.
struct Nested<'a, 'b> {
    ast: &'b Ast<'a>,
    read: NodeId,
    nested: bool,
}

impl<'a> Visit<'a> for Nested<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    #[inline]
    fn visit_expr(&mut self, node: Expr) {
        if self.nested {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_function(&mut self, _node: Function) {}

    #[inline]
    fn visit_arrow_function_expression(&mut self, _node: ArrowFunctionExpression) {}

    #[inline]
    fn visit_class(&mut self, _node: Class) {}

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        if node.node_id() == self.read {
            self.nested = false;
        }
    }
}

/// Finds `this`, `arguments`, `super`, and `new.target` in a function's own
/// context (matching `ArrowContext`), as well as direct `eval` calls and the
/// names `await` and `yield` anywhere inside the visited tree.
struct InlineContext<'a, 'b> {
    ast: &'b Ast<'a>,
    root: NodeId,
    own_context: bool,
    found: bool,
}

impl<'a> Visit<'a> for InlineContext<'a, '_> {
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
    fn visit_decl(&mut self, node: Decl) {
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
    fn visit_binding_pattern(&mut self, node: BindingPattern) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_assignment_target(&mut self, node: AssignmentTarget) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_property_key(&mut self, node: PropertyKey) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_argument(&mut self, node: Argument) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_object_property_kind(&mut self, node: ObjectPropertyKind) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_formal_parameter_item(&mut self, node: FormalParameterItem) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_class_element(&mut self, node: ClassElement) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    fn visit_function(&mut self, node: Function) {
        if self.found {
            return;
        }
        if node.node_id() == self.root {
            node.visit_children_with(self);
            return;
        }
        let prev = self.own_context;
        self.own_context = false;
        node.visit_children_with(self);
        self.own_context = prev;
    }

    fn visit_class(&mut self, node: Class) {
        if self.found {
            return;
        }
        let ast = self.ast;
        for id in node.decorators(ast).iter() {
            ast.get_node_in_sub_range(id).visit_with(self);
            if self.found {
                return;
            }
        }
        if let Some(super_class) = node.super_class(ast) {
            super_class.visit_with(self);
            if self.found {
                return;
            }
        }
        for id in node.body(ast).body(ast).iter() {
            if self.found {
                return;
            }
            match ast.class_element_data(ast.get_node_in_sub_range(id)) {
                ClassElementData::MethodDefinition(method) => {
                    for id in method.decorators(ast).iter() {
                        ast.get_node_in_sub_range(id).visit_with(self);
                        if self.found {
                            return;
                        }
                    }
                    if method.computed(ast) {
                        method.key(ast).visit_with(self);
                        if self.found {
                            return;
                        }
                    }
                    method.value(ast).visit_with(self);
                }
                ClassElementData::PropertyDefinition(property) => {
                    for id in property.decorators(ast).iter() {
                        ast.get_node_in_sub_range(id).visit_with(self);
                        if self.found {
                            return;
                        }
                    }
                    if property.computed(ast) {
                        property.key(ast).visit_with(self);
                        if self.found {
                            return;
                        }
                    }
                    if let Some(value) = property.value(ast) {
                        let prev = self.own_context;
                        self.own_context = false;
                        value.visit_with(self);
                        self.own_context = prev;
                    }
                }
                ClassElementData::StaticBlock(block) => {
                    let prev = self.own_context;
                    self.own_context = false;
                    block.visit_with(self);
                    self.own_context = prev;
                }
                ClassElementData::TsMethodDefinition(_) | ClassElementData::TsIndexSignature(_) => {
                }
            }
        }
    }

    #[inline]
    fn visit_this_expression(&mut self, _node: ThisExpression) {
        if self.own_context {
            self.found = true;
        }
    }

    #[inline]
    fn visit_super(&mut self, _node: Super) {
        if self.own_context {
            self.found = true;
        }
    }

    #[inline]
    fn visit_meta_property(&mut self, _node: MetaProperty) {
        if self.own_context {
            self.found = true;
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
        if self.found {
            return;
        }
        let name = node.name(self.ast);
        let len = name.len();
        if len == 5 && matches!(self.ast.get_utf8(name), "await" | "yield")
            || self.own_context && len == 9 && self.ast.get_utf8(name) == "arguments"
        {
            self.found = true;
        }
    }

    #[inline]
    fn visit_binding_identifier(&mut self, node: BindingIdentifier) {
        if !self.found {
            let name = node.name(self.ast);
            if name.len() == 5 && matches!(self.ast.get_utf8(name), "await" | "yield") {
                self.found = true;
            }
        }
    }
}

/// Finds direct `eval` calls, and the names `await` and `yield`.
struct Names<'a, 'b> {
    ast: &'b Ast<'a>,
    found: bool,
}

impl<'a> Visit<'a> for Names<'a, '_> {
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
    fn visit_decl(&mut self, node: Decl) {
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
    fn visit_binding_pattern(&mut self, node: BindingPattern) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_assignment_target(&mut self, node: AssignmentTarget) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_property_key(&mut self, node: PropertyKey) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_argument(&mut self, node: Argument) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_object_property_kind(&mut self, node: ObjectPropertyKind) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_formal_parameter_item(&mut self, node: FormalParameterItem) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_class_element(&mut self, node: ClassElement) {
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
        if self.found {
            return;
        }
        let name = node.name(self.ast);
        if name.len() == 5 && matches!(self.ast.get_utf8(name), "await" | "yield") {
            self.found = true;
        }
    }

    #[inline]
    fn visit_binding_identifier(&mut self, node: BindingIdentifier) {
        if !self.found {
            let name = node.name(self.ast);
            if name.len() == 5 && matches!(self.ast.get_utf8(name), "await" | "yield") {
                self.found = true;
            }
        }
    }
}

/// Finds reads in `blocked` that would no longer be nested relative to their
/// declaration container if moved to the current call site, or that could be
/// folded away during argument substitution or dropped when the call result
/// is unused.
struct Blocked<'a, 'b> {
    ast: &'b Ast<'a>,
    blocked: &'b IdSet<NodeId>,
    containers: &'b FxHashMap<NodeId, Option<NodeId>>,
    pure_calls: &'b IdSet<NodeId>,
    nesting: &'b [NodeId],
    /// Execution containers entered inside the returned value itself, matching
    /// `Compressor::nesting` (`Function`, `ArrowFunctionExpression`, `Class`
    /// body, `StaticBlock`).
    inner_nesting: Vec<NodeId>,
    has_constant_arg: bool,
    has_substitution: bool,
    discarded: bool,
    in_droppable: bool,
    in_typeof: bool,
    found: bool,
}

impl<'a> Visit<'a> for Blocked<'a, '_> {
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
    fn visit_function(&mut self, node: Function) {
        if self.found {
            return;
        }
        self.inner_nesting.push(node.node_id());
        node.visit_children_with(self);
        self.inner_nesting.pop();
    }

    #[inline]
    fn visit_arrow_function_expression(&mut self, node: ArrowFunctionExpression) {
        if self.found {
            return;
        }
        self.inner_nesting.push(node.node_id());
        node.visit_children_with(self);
        self.inner_nesting.pop();
    }

    #[inline]
    fn visit_class(&mut self, node: Class) {
        if self.found {
            return;
        }
        let ast = self.ast;
        // Keep decorators and `super_class` outside the class container,
        // matching `Compressor::walk_class`.
        node.decorators(ast).visit_with(self);
        if let Some(super_class) = node.super_class(ast) {
            super_class.visit_with(self);
        }
        if self.found {
            return;
        }
        self.inner_nesting.push(node.node_id());
        node.body(ast).visit_with(self);
        self.inner_nesting.pop();
    }

    #[inline]
    fn visit_static_block(&mut self, node: StaticBlock) {
        if self.found {
            return;
        }
        self.inner_nesting.push(node.node_id());
        node.visit_children_with(self);
        self.inner_nesting.pop();
    }

    #[inline]
    fn visit_expr(&mut self, node: Expr) {
        if self.found {
            return;
        }
        match self.ast.expr_data(node) {
            ExprData::ConditionalExpression(_) | ExprData::LogicalExpression(_) => {
                let prev = self.in_droppable;
                self.in_droppable = true;
                node.visit_children_with(self);
                self.in_droppable = prev;
            }
            ExprData::SequenceExpression(sequence) => {
                let expressions = sequence.expressions(self.ast);
                let last = expressions.len().saturating_sub(1);
                for (index, slot) in expressions.iter().enumerate() {
                    if self.found {
                        break;
                    }
                    let expr = self.ast.get_node_in_sub_range(slot);
                    if index < last {
                        let prev = self.in_droppable;
                        self.in_droppable = true;
                        expr.visit_with(self);
                        self.in_droppable = prev;
                    } else {
                        expr.visit_with(self);
                    }
                }
            }
            ExprData::UnaryExpression(unary)
                if unary.operator(self.ast) == UnaryOperator::Typeof =>
            {
                let prev = self.in_typeof;
                self.in_typeof = true;
                unary.argument(self.ast).visit_with(self);
                self.in_typeof = prev;
            }
            ExprData::IdentifierReference(_)
            | ExprData::ParenthesizedExpression(_)
            | ExprData::Function(_)
            | ExprData::ArrowFunctionExpression(_)
            | ExprData::Class(_)
            | ExprData::UnaryExpression(_)
            | ExprData::BinaryExpression(_)
            | ExprData::ArrayExpression(_)
            | ExprData::ObjectExpression(_)
            | ExprData::TemplateLiteral(_) => node.visit_children_with(self),
            ExprData::CallExpression(_) | ExprData::NewExpression(_)
                if self.discarded
                    && self.inner_nesting.is_empty()
                    && super::effects::pure_arguments(self.ast, node).is_none()
                    && !self.pure_calls.contains(node.node_id()) =>
            {
                self.discarded = false;
                node.visit_children_with(self);
                self.discarded = true;
            }
            ExprData::CallExpression(_) | ExprData::NewExpression(_) => {
                node.visit_children_with(self);
            }
            _ if self.discarded && self.inner_nesting.is_empty() => {
                self.discarded = false;
                node.visit_children_with(self);
                self.discarded = true;
            }
            _ => node.visit_children_with(self),
        }
    }

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        if !self.found && self.blocked.contains(node.node_id()) {
            let still_nested = match self.containers.get(&node.node_id()).copied().flatten() {
                Some(decl_container) => {
                    if self.inner_nesting.is_empty() {
                        self.nesting
                            .split_last()
                            .is_some_and(|(_, ancestors)| ancestors.contains(&decl_container))
                    } else {
                        self.nesting.contains(&decl_container)
                            || self
                                .inner_nesting
                                .split_last()
                                .is_some_and(|(_, ancestors)| ancestors.contains(&decl_container))
                    }
                }
                None => false,
            };
            if !still_nested
                || self.discarded
                || (self.in_droppable && self.has_constant_arg)
                || (self.in_typeof && self.has_substitution)
            {
                self.found = true;
            }
        }
    }
}

/// Result of substituting parameter reads inside an expression.
enum Subst {
    Unchanged,
    Mutated,
    Replaced(Expr),
}

/// Replaces parameter reads with their arguments in a returned value, and
/// compresses the expressions around them again with their position flags.
struct Substitute<'c> {
    compressor: &'c mut Compressor,
    replacements: FxHashMap<NodeId, Expr>,
}

impl Substitute<'_> {
    fn walk_expr(&mut self, ast: &mut Ast<'_>, node: Expr, flags: Flags) -> Subst {
        if self.replacements.is_empty() {
            return Subst::Unchanged;
        }
        let mut changed = false;
        macro_rules! walk {
            ($child:expr, $child_flags:expr, $new:ident => $apply:expr) => {
                match self.walk_expr(ast, $child, $child_flags) {
                    Subst::Unchanged => {}
                    Subst::Mutated => changed = true,
                    Subst::Replaced($new) => {
                        $apply;
                        changed = true;
                    }
                }
            };
        }
        match ast.expr_data(node) {
            ExprData::IdentifierReference(_) => {
                return match self.replacements.remove(&node.node_id()) {
                    Some(argument) => Subst::Replaced(argument),
                    None => Subst::Unchanged,
                };
            }
            ExprData::NumericLiteral(_)
            | ExprData::StringLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::ThisExpression(_)
            | ExprData::Super(_)
            | ExprData::MetaProperty(_)
            | ExprData::PrivateIdentifier(_) => return Subst::Unchanged,
            ExprData::ParenthesizedExpression(parenthesized) => {
                walk!(parenthesized.expression(ast), flags, new => parenthesized.set_expression(ast, new));
            }
            ExprData::MemberExpression(member) => {
                walk!(member.object(ast), 0, new => member.set_object(ast, new));
                if member.computed(ast)
                    && let PropertyKeyData::Expr(prop) = ast.property_key_data(member.property(ast))
                {
                    walk!(prop, 0, new => member.set_property(ast, PropertyKey::Expr(new)));
                }
            }
            ExprData::CallExpression(call) => {
                walk!(
                    call.callee(ast),
                    REFERENCE_POSITION | KEPT_MEMBER,
                    new => call.set_callee(ast, new)
                );
                changed |= self.walk_arguments(ast, call.arguments(ast));
            }
            ExprData::NewExpression(new_expr) => {
                walk!(new_expr.callee(ast), 0, new => new_expr.set_callee(ast, new));
                changed |= self.walk_arguments(ast, new_expr.arguments(ast));
            }
            ExprData::BinaryExpression(binary) => {
                walk!(binary.left(ast), 0, new => binary.set_left(ast, new));
                walk!(binary.right(ast), 0, new => binary.set_right(ast, new));
            }
            ExprData::LogicalExpression(logical) => {
                walk!(logical.left(ast), 0, new => logical.set_left(ast, new));
                walk!(logical.right(ast), 0, new => logical.set_right(ast, new));
            }
            ExprData::ConditionalExpression(conditional) => {
                walk!(conditional.test(ast), 0, new => conditional.set_test(ast, new));
                walk!(conditional.consequent(ast), 0, new => conditional.set_consequent(ast, new));
                walk!(conditional.alternate(ast), 0, new => conditional.set_alternate(ast, new));
            }
            ExprData::SequenceExpression(sequence) => {
                changed |= self.walk_expr_list(ast, sequence.expressions(ast));
            }
            ExprData::UnaryExpression(unary) => {
                let arg_flags = match unary.operator(ast) {
                    UnaryOperator::Delete => REFERENCE_POSITION | KEPT_MEMBER,
                    UnaryOperator::Typeof => REFERENCE_POSITION | TYPEOF_MEMBER,
                    _ => 0,
                };
                walk!(unary.argument(ast), arg_flags, new => unary.set_argument(ast, new));
            }
            ExprData::UpdateExpression(update) => {
                changed |= self.walk_simple_assignment_target(ast, update.argument(ast));
            }
            ExprData::AssignmentExpression(assignment) => {
                let left = assignment.left(ast);
                let mut right_flags = 0;
                match ast.assignment_target_data(left) {
                    AssignmentTargetData::SimpleAssignmentTarget(target) => {
                        if let SimpleAssignmentTargetData::IdentifierReference(_) =
                            ast.simple_assignment_target_data(target)
                        {
                            if matches!(
                                assignment.operator(ast),
                                AssignmentOperator::Assign
                                    | AssignmentOperator::LogicalAndAssign
                                    | AssignmentOperator::LogicalOrAssign
                                    | AssignmentOperator::NullishAssign
                            ) {
                                right_flags = NAMING_POSITION;
                            }
                        } else {
                            changed |= self.walk_simple_assignment_target(ast, target);
                        }
                    }
                    AssignmentTargetData::ArrayAssignmentTarget(array) => {
                        changed |= self.walk_array_pattern(ast, array);
                    }
                    AssignmentTargetData::ObjectAssignmentTarget(object) => {
                        changed |= self.walk_object_pattern(ast, object);
                    }
                }
                walk!(assignment.right(ast), right_flags, new => assignment.set_right(ast, new));
            }
            ExprData::ArrayExpression(array) => {
                let elements = array.elements(ast);
                for slot in elements.iter() {
                    if self.replacements.is_empty() {
                        break;
                    }
                    let Some(elem) = ast.get_node_in_sub_range(slot) else {
                        continue;
                    };
                    match ast.argument_data(elem) {
                        ArgumentData::Expr(expr) => {
                            walk!(expr, 0, new => elements.replace_slot(ast, slot, Some(Argument::Expr(new))));
                        }
                        ArgumentData::SpreadElement(spread) => {
                            walk!(spread.argument(ast), 0, new => spread.set_argument(ast, new));
                        }
                    }
                }
            }
            ExprData::ObjectExpression(object) => {
                for slot in object.properties(ast).iter() {
                    if self.replacements.is_empty() {
                        break;
                    }
                    match ast.object_property_kind_data(ast.get_node_in_sub_range(slot)) {
                        ObjectPropertyKindData::ObjectProperty(prop) => {
                            let mut prop_changed = false;
                            if prop.computed(ast)
                                && let PropertyKeyData::Expr(key) =
                                    ast.property_key_data(prop.key(ast))
                            {
                                match self.walk_expr(ast, key, 0) {
                                    Subst::Unchanged => {}
                                    Subst::Mutated => prop_changed = true,
                                    Subst::Replaced(new) => {
                                        prop.set_key(ast, PropertyKey::Expr(new));
                                        prop_changed = true;
                                    }
                                }
                            }
                            match self.walk_expr(ast, prop.value(ast), NAMING_POSITION) {
                                Subst::Unchanged => {}
                                Subst::Mutated => prop_changed = true,
                                Subst::Replaced(new) => {
                                    prop.set_value(ast, new);
                                    prop_changed = true;
                                }
                            }
                            if prop_changed {
                                // `{ a }` becomes `{ a: 1 }`, and `{ ["a"]: a }` becomes `{ a }`.
                                if self.compressor.options.properties {
                                    super::properties::object_property(ast, prop);
                                }
                                super::update_shorthand(
                                    ast,
                                    prop,
                                    self.compressor.options.target >= 2015,
                                );
                                changed = true;
                            }
                        }
                        ObjectPropertyKindData::SpreadElement(spread) => {
                            walk!(spread.argument(ast), 0, new => spread.set_argument(ast, new));
                        }
                    }
                }
            }
            ExprData::TemplateLiteral(template) => {
                changed |= self.walk_expr_list(ast, template.expressions(ast));
            }
            ExprData::TaggedTemplateExpression(tagged) => {
                walk!(
                    tagged.tag(ast),
                    REFERENCE_POSITION | KEPT_MEMBER,
                    new => tagged.set_tag(ast, new)
                );
                changed |= self.walk_expr_list(ast, tagged.quasi(ast).expressions(ast));
            }
            ExprData::ChainExpression(chain) => {
                walk!(chain.expression(ast), 0, new => chain.set_expression(ast, new));
            }
            ExprData::AwaitExpression(await_expr) => {
                walk!(await_expr.argument(ast), 0, new => await_expr.set_argument(ast, new));
            }
            ExprData::YieldExpression(yield_expr) => {
                if let Some(arg) = yield_expr.argument(ast) {
                    walk!(arg, 0, new => yield_expr.set_argument(ast, Some(new)));
                }
            }
            ExprData::ImportExpression(import_expr) => {
                walk!(import_expr.source(ast), 0, new => import_expr.set_source(ast, new));
                if let Some(options) = import_expr.options(ast) {
                    walk!(options, 0, new => import_expr.set_options(ast, Some(new)));
                }
            }
            ExprData::Function(function) => {
                changed |= self.walk_function(ast, function);
            }
            ExprData::ArrowFunctionExpression(arrow) => {
                self.compressor.nesting.push(arrow.node_id());
                changed |= self.walk_formal_parameters(ast, arrow.params(ast));
                match ast.arrow_function_body_data(arrow.body(ast)) {
                    ArrowFunctionBodyData::Expr(expr) => {
                        walk!(expr, 0, new => arrow.set_body(ast, ArrowFunctionBody::Expr(new)));
                    }
                    ArrowFunctionBodyData::FunctionBody(body) => {
                        changed |= self.walk_stmt_list(ast, body.body(ast));
                    }
                }
                self.compressor.nesting.pop();
            }
            ExprData::Class(class) => {
                changed |= self.walk_class(ast, class);
            }
            ExprData::TsAsExpression(expr) => {
                walk!(expr.expression(ast), 0, new => expr.set_expression(ast, new));
            }
            ExprData::TsSatisfiesExpression(expr) => {
                walk!(expr.expression(ast), 0, new => expr.set_expression(ast, new));
            }
            ExprData::TsTypeAssertion(expr) => {
                walk!(expr.expression(ast), 0, new => expr.set_expression(ast, new));
            }
            ExprData::TsNonNullExpression(expr) => {
                walk!(expr.expression(ast), 0, new => expr.set_expression(ast, new));
            }
            ExprData::TsInstantiationExpression(expr) => {
                walk!(expr.expression(ast), 0, new => expr.set_expression(ast, new));
            }
            ExprData::JsxElement(el) => {
                changed |= self.walk_jsx_element(ast, el);
            }
            ExprData::JsxFragment(frag) => {
                changed |= self.walk_jsx_children(ast, frag.children(ast));
            }
        }
        if !changed {
            return Subst::Unchanged;
        }
        // The inlined body contained no direct eval. If its callee became
        // the identifier `eval` through substitution, keep the call indirect.
        if let ExprData::CallExpression(call) = ast.expr_data(node)
            && crate::dynamic::direct_eval(ast, call).is_some()
        {
            let callee = call.callee(ast);
            let indirect = super::unbound_value(ast, ast.span(callee.node_id()), callee);
            call.set_callee(ast, indirect);
        }
        match self.compressor.recompress(ast, node, flags) {
            Some(new) => Subst::Replaced(new),
            None => Subst::Mutated,
        }
    }

    fn walk_expr_list(&mut self, ast: &mut Ast<'_>, list: SubRange<Expr>) -> bool {
        let mut changed = false;
        for slot in list.iter() {
            if self.replacements.is_empty() {
                break;
            }
            let expr = ast.get_node_in_sub_range(slot);
            match self.walk_expr(ast, expr, 0) {
                Subst::Unchanged => {}
                Subst::Mutated => changed = true,
                Subst::Replaced(new) => {
                    list.replace_slot(ast, slot, new);
                    changed = true;
                }
            }
        }
        changed
    }

    fn walk_arguments(&mut self, ast: &mut Ast<'_>, arguments: SubRange<Argument>) -> bool {
        let mut changed = false;
        for slot in arguments.iter() {
            if self.replacements.is_empty() {
                break;
            }
            match ast.argument_data(ast.get_node_in_sub_range(slot)) {
                ArgumentData::Expr(arg) => match self.walk_expr(ast, arg, 0) {
                    Subst::Unchanged => {}
                    Subst::Mutated => changed = true,
                    Subst::Replaced(new) => {
                        arguments.replace_slot(ast, slot, Argument::Expr(new));
                        changed = true;
                    }
                },
                ArgumentData::SpreadElement(spread) => {
                    match self.walk_expr(ast, spread.argument(ast), 0) {
                        Subst::Unchanged => {}
                        Subst::Mutated => changed = true,
                        Subst::Replaced(new) => {
                            spread.set_argument(ast, new);
                            changed = true;
                        }
                    }
                }
            }
        }
        changed
    }

    fn walk_decorators(&mut self, ast: &mut Ast<'_>, decorators: SubRange<Decorator>) -> bool {
        let mut changed = false;
        for slot in decorators.iter() {
            if self.replacements.is_empty() {
                break;
            }
            let dec = ast.get_node_in_sub_range(slot);
            match self.walk_expr(ast, dec.expression(ast), 0) {
                Subst::Unchanged => {}
                Subst::Mutated => changed = true,
                Subst::Replaced(new) => {
                    dec.set_expression(ast, new);
                    changed = true;
                }
            }
        }
        changed
    }

    fn walk_simple_assignment_target(
        &mut self,
        ast: &mut Ast<'_>,
        target: SimpleAssignmentTarget,
    ) -> bool {
        if self.replacements.is_empty() {
            return false;
        }
        match ast.simple_assignment_target_data(target) {
            SimpleAssignmentTargetData::IdentifierReference(_) => false,
            SimpleAssignmentTargetData::MemberExpression(member) => {
                let mut changed = false;
                match self.walk_expr(ast, member.object(ast), 0) {
                    Subst::Unchanged => {}
                    Subst::Mutated => changed = true,
                    Subst::Replaced(new) => {
                        member.set_object(ast, new);
                        changed = true;
                    }
                }
                if member.computed(ast)
                    && let PropertyKeyData::Expr(prop) = ast.property_key_data(member.property(ast))
                {
                    match self.walk_expr(ast, prop, 0) {
                        Subst::Unchanged => {}
                        Subst::Mutated => changed = true,
                        Subst::Replaced(new) => {
                            member.set_property(ast, PropertyKey::Expr(new));
                            if self.compressor.options.properties {
                                super::properties::member(ast, member);
                            }
                            changed = true;
                        }
                    }
                }
                changed
            }
            SimpleAssignmentTargetData::TsAsExpression(expr) => {
                match self.walk_expr(ast, expr.expression(ast), 0) {
                    Subst::Unchanged => false,
                    Subst::Mutated => true,
                    Subst::Replaced(new) => {
                        expr.set_expression(ast, new);
                        true
                    }
                }
            }
            SimpleAssignmentTargetData::TsSatisfiesExpression(expr) => {
                match self.walk_expr(ast, expr.expression(ast), 0) {
                    Subst::Unchanged => false,
                    Subst::Mutated => true,
                    Subst::Replaced(new) => {
                        expr.set_expression(ast, new);
                        true
                    }
                }
            }
            SimpleAssignmentTargetData::TsTypeAssertion(expr) => {
                match self.walk_expr(ast, expr.expression(ast), 0) {
                    Subst::Unchanged => false,
                    Subst::Mutated => true,
                    Subst::Replaced(new) => {
                        expr.set_expression(ast, new);
                        true
                    }
                }
            }
            SimpleAssignmentTargetData::TsNonNullExpression(expr) => {
                match self.walk_expr(ast, expr.expression(ast), 0) {
                    Subst::Unchanged => false,
                    Subst::Mutated => true,
                    Subst::Replaced(new) => {
                        expr.set_expression(ast, new);
                        true
                    }
                }
            }
        }
    }

    fn walk_assignment_target(&mut self, ast: &mut Ast<'_>, target: AssignmentTarget) -> bool {
        match ast.assignment_target_data(target) {
            AssignmentTargetData::SimpleAssignmentTarget(simple) => {
                self.walk_simple_assignment_target(ast, simple)
            }
            AssignmentTargetData::ArrayAssignmentTarget(array) => {
                self.walk_array_pattern(ast, array)
            }
            AssignmentTargetData::ObjectAssignmentTarget(object) => {
                self.walk_object_pattern(ast, object)
            }
        }
    }

    fn walk_binding_pattern(&mut self, ast: &mut Ast<'_>, pattern: BindingPattern) -> bool {
        if self.replacements.is_empty() {
            return false;
        }
        match ast.binding_pattern_data(pattern) {
            BindingPatternData::BindingIdentifier(_) => false,
            BindingPatternData::SimpleAssignmentTarget(target) => {
                self.walk_simple_assignment_target(ast, target)
            }
            BindingPatternData::AssignmentPattern(assign) => {
                let mut changed = self.walk_binding_pattern(ast, assign.left(ast));
                match self.walk_expr(ast, assign.right(ast), NAMING_POSITION) {
                    Subst::Unchanged => {}
                    Subst::Mutated => changed = true,
                    Subst::Replaced(new) => {
                        assign.set_right(ast, new);
                        changed = true;
                    }
                }
                changed
            }
            BindingPatternData::BindingRestElement(rest) => {
                self.walk_binding_pattern(ast, rest.argument(ast))
            }
            BindingPatternData::ArrayPattern(array) => self.walk_array_pattern(ast, array),
            BindingPatternData::ObjectPattern(object) => self.walk_object_pattern(ast, object),
        }
    }

    fn walk_array_pattern(&mut self, ast: &mut Ast<'_>, array: ArrayPattern) -> bool {
        let mut changed = false;
        for slot in array.elements(ast).iter() {
            if self.replacements.is_empty() {
                break;
            }
            if let Some(elem) = ast.get_node_in_sub_range(slot) {
                changed |= self.walk_binding_pattern(ast, elem);
            }
        }
        if let Some(rest) = array.rest(ast) {
            changed |= self.walk_binding_pattern(ast, rest.argument(ast));
        }
        changed
    }

    fn walk_object_pattern(&mut self, ast: &mut Ast<'_>, object: ObjectPattern) -> bool {
        let mut changed = false;
        for slot in object.properties(ast).iter() {
            if self.replacements.is_empty() {
                break;
            }
            let prop = ast.get_node_in_sub_range(slot);
            if prop.computed(ast)
                && let PropertyKeyData::Expr(key) = ast.property_key_data(prop.key(ast))
            {
                match self.walk_expr(ast, key, 0) {
                    Subst::Unchanged => {}
                    Subst::Mutated => changed = true,
                    Subst::Replaced(new) => {
                        prop.set_key(ast, PropertyKey::Expr(new));
                        changed = true;
                    }
                }
            }
            changed |= self.walk_binding_pattern(ast, prop.value(ast));
        }
        if let Some(rest) = object.rest(ast) {
            changed |= self.walk_binding_pattern(ast, rest.argument(ast));
        }
        changed
    }

    fn walk_formal_parameters(&mut self, ast: &mut Ast<'_>, params: FormalParameters) -> bool {
        let mut changed = false;
        for slot in params.items(ast).iter() {
            if self.replacements.is_empty() {
                break;
            }
            match ast.formal_parameter_item_data(ast.get_node_in_sub_range(slot)) {
                FormalParameterItemData::FormalParameter(param) => {
                    changed |= self.walk_formal_parameter(ast, param);
                }
                FormalParameterItemData::TsParameterProperty(prop) => {
                    changed |= self.walk_decorators(ast, prop.decorators(ast));
                    changed |= self.walk_formal_parameter(ast, prop.parameter(ast));
                }
            }
        }
        if let Some(rest) = params.rest(ast) {
            changed |= self.walk_decorators(ast, rest.decorators(ast));
            changed |= self.walk_formal_parameter_pattern(ast, rest.argument(ast));
        }
        changed
    }

    fn walk_formal_parameter(&mut self, ast: &mut Ast<'_>, param: FormalParameter) -> bool {
        let mut changed = self.walk_decorators(ast, param.decorators(ast));
        changed |= self.walk_formal_parameter_pattern(ast, param.pattern(ast));
        if let Some(init) = param.initializer(ast) {
            match self.walk_expr(ast, init, NAMING_POSITION) {
                Subst::Unchanged => {}
                Subst::Mutated => changed = true,
                Subst::Replaced(new) => {
                    param.set_initializer(ast, Some(new));
                    changed = true;
                }
            }
        }
        changed
    }

    fn walk_formal_parameter_pattern(
        &mut self,
        ast: &mut Ast<'_>,
        pattern: FormalParameterPattern,
    ) -> bool {
        match ast.formal_parameter_pattern_data(pattern) {
            FormalParameterPatternData::BindingIdentifier(_) => false,
            FormalParameterPatternData::ArrayPattern(array) => self.walk_array_pattern(ast, array),
            FormalParameterPatternData::ObjectPattern(object) => {
                self.walk_object_pattern(ast, object)
            }
        }
    }

    fn walk_function(&mut self, ast: &mut Ast<'_>, function: Function) -> bool {
        self.compressor.nesting.push(function.node_id());
        let mut changed = self.walk_formal_parameters(ast, function.params(ast));
        changed |= self.walk_stmt_list(ast, function.body(ast).body(ast));
        self.compressor.nesting.pop();
        changed
    }

    fn walk_class(&mut self, ast: &mut Ast<'_>, class: Class) -> bool {
        let mut changed = self.walk_decorators(ast, class.decorators(ast));
        if let Some(super_class) = class.super_class(ast) {
            match self.walk_expr(ast, super_class, 0) {
                Subst::Unchanged => {}
                Subst::Mutated => changed = true,
                Subst::Replaced(new) => {
                    class.set_super_class(ast, Some(new));
                    changed = true;
                }
            }
        }
        self.compressor.nesting.push(class.node_id());
        for slot in class.body(ast).body(ast).iter() {
            if self.replacements.is_empty() {
                break;
            }
            match ast.class_element_data(ast.get_node_in_sub_range(slot)) {
                ClassElementData::MethodDefinition(method) => {
                    changed |= self.walk_decorators(ast, method.decorators(ast));
                    if method.computed(ast)
                        && let PropertyKeyData::Expr(key) = ast.property_key_data(method.key(ast))
                    {
                        match self.walk_expr(ast, key, 0) {
                            Subst::Unchanged => {}
                            Subst::Mutated => changed = true,
                            Subst::Replaced(new) => {
                                method.set_key(ast, PropertyKey::Expr(new));
                                changed = true;
                            }
                        }
                    }
                    changed |= self.walk_function(ast, method.value(ast));
                }
                ClassElementData::PropertyDefinition(prop) => {
                    changed |= self.walk_decorators(ast, prop.decorators(ast));
                    if prop.computed(ast)
                        && let PropertyKeyData::Expr(key) = ast.property_key_data(prop.key(ast))
                    {
                        match self.walk_expr(ast, key, 0) {
                            Subst::Unchanged => {}
                            Subst::Mutated => changed = true,
                            Subst::Replaced(new) => {
                                prop.set_key(ast, PropertyKey::Expr(new));
                                changed = true;
                            }
                        }
                    }
                    if let Some(val) = prop.value(ast) {
                        match self.walk_expr(ast, val, NAMING_POSITION) {
                            Subst::Unchanged => {}
                            Subst::Mutated => changed = true,
                            Subst::Replaced(new) => {
                                prop.set_value(ast, Some(new));
                                changed = true;
                            }
                        }
                    }
                }
                ClassElementData::StaticBlock(block) => {
                    self.compressor.nesting.push(block.node_id());
                    changed |= self.walk_stmt_list(ast, block.body(ast));
                    self.compressor.nesting.pop();
                }
                ClassElementData::TsMethodDefinition(method) => {
                    changed |= self.walk_decorators(ast, method.decorators(ast));
                    if method.computed(ast)
                        && let PropertyKeyData::Expr(key) = ast.property_key_data(method.key(ast))
                    {
                        match self.walk_expr(ast, key, 0) {
                            Subst::Unchanged => {}
                            Subst::Mutated => changed = true,
                            Subst::Replaced(new) => {
                                method.set_key(ast, PropertyKey::Expr(new));
                                changed = true;
                            }
                        }
                    }
                    changed |= self.walk_formal_parameters(ast, method.value(ast).params(ast));
                }
                ClassElementData::TsIndexSignature(_) => {}
            }
        }
        self.compressor.nesting.pop();
        changed
    }

    fn walk_stmt_list(&mut self, ast: &mut Ast<'_>, list: SubRange<Stmt>) -> bool {
        let mut changed = false;
        for slot in list.iter() {
            if self.replacements.is_empty() {
                break;
            }
            changed |= self.walk_stmt(ast, ast.get_node_in_sub_range(slot));
        }
        changed
    }

    fn walk_var_decl(&mut self, ast: &mut Ast<'_>, decl: VariableDeclaration) -> bool {
        let mut changed = false;
        for slot in decl.declarators(ast).iter() {
            if self.replacements.is_empty() {
                break;
            }
            let declarator = ast.get_node_in_sub_range(slot);
            changed |= self.walk_binding_pattern(ast, declarator.id(ast));
            if let Some(init) = declarator.init(ast) {
                match self.walk_expr(ast, init, NAMING_POSITION) {
                    Subst::Unchanged => {}
                    Subst::Mutated => changed = true,
                    Subst::Replaced(new) => {
                        declarator.set_init(ast, Some(new));
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    fn walk_stmt(&mut self, ast: &mut Ast<'_>, stmt: Stmt) -> bool {
        if self.replacements.is_empty() {
            return false;
        }
        let mut changed = false;
        macro_rules! walk {
            ($child:expr, $new:ident => $apply:expr) => {
                match self.walk_expr(ast, $child, 0) {
                    Subst::Unchanged => {}
                    Subst::Mutated => changed = true,
                    Subst::Replaced($new) => {
                        $apply;
                        changed = true;
                    }
                }
            };
        }
        match ast.stmt_data(stmt) {
            StmtData::ExpressionStatement(s) => {
                walk!(s.expression(ast), new => s.set_expression(ast, new));
            }
            StmtData::ReturnStatement(s) => {
                if let Some(arg) = s.argument(ast) {
                    walk!(arg, new => s.set_argument(ast, Some(new)));
                }
            }
            StmtData::BlockStatement(s) => {
                changed |= self.walk_stmt_list(ast, s.body(ast));
            }
            StmtData::IfStatement(s) => {
                walk!(s.test(ast), new => s.set_test(ast, new));
                changed |= self.walk_stmt(ast, s.consequent(ast));
                if let Some(alt) = s.alternate(ast) {
                    changed |= self.walk_stmt(ast, alt);
                }
            }
            StmtData::Declaration(decl) => match ast.decl_data(decl) {
                DeclData::VariableDeclaration(v) => changed |= self.walk_var_decl(ast, v),
                DeclData::Function(f) => changed |= self.walk_function(ast, f),
                DeclData::Class(c) => changed |= self.walk_class(ast, c),
                _ => {}
            },
            StmtData::ThrowStatement(s) => {
                walk!(s.argument(ast), new => s.set_argument(ast, new));
            }
            StmtData::WhileStatement(s) => {
                walk!(s.test(ast), new => s.set_test(ast, new));
                changed |= self.walk_stmt(ast, s.body(ast));
            }
            StmtData::DoWhileStatement(s) => {
                changed |= self.walk_stmt(ast, s.body(ast));
                walk!(s.test(ast), new => s.set_test(ast, new));
            }
            StmtData::ForStatement(s) => {
                if let Some(init) = s.init(ast) {
                    match ast.for_statement_init_data(init) {
                        ForStatementInitData::VariableDeclaration(v) => {
                            changed |= self.walk_var_decl(ast, v);
                        }
                        ForStatementInitData::Expr(e) => {
                            walk!(e, new => s.set_init(ast, Some(ForStatementInit::Expr(new))));
                        }
                    }
                }
                if let Some(test) = s.test(ast) {
                    walk!(test, new => s.set_test(ast, Some(new)));
                }
                if let Some(update) = s.update(ast) {
                    walk!(update, new => s.set_update(ast, Some(new)));
                }
                changed |= self.walk_stmt(ast, s.body(ast));
            }
            StmtData::ForInStatement(s) => {
                match ast.for_statement_left_data(s.left(ast)) {
                    ForStatementLeftData::VariableDeclaration(v) => {
                        changed |= self.walk_var_decl(ast, v);
                    }
                    ForStatementLeftData::AssignmentTarget(t) => {
                        changed |= self.walk_assignment_target(ast, t);
                    }
                }
                walk!(s.right(ast), new => s.set_right(ast, new));
                changed |= self.walk_stmt(ast, s.body(ast));
            }
            StmtData::ForOfStatement(s) => {
                match ast.for_statement_left_data(s.left(ast)) {
                    ForStatementLeftData::VariableDeclaration(v) => {
                        changed |= self.walk_var_decl(ast, v);
                    }
                    ForStatementLeftData::AssignmentTarget(t) => {
                        changed |= self.walk_assignment_target(ast, t);
                    }
                }
                walk!(s.right(ast), new => s.set_right(ast, new));
                changed |= self.walk_stmt(ast, s.body(ast));
            }
            StmtData::SwitchStatement(s) => {
                walk!(s.discriminant(ast), new => s.set_discriminant(ast, new));
                for slot in s.cases(ast).iter() {
                    if self.replacements.is_empty() {
                        break;
                    }
                    let case = ast.get_node_in_sub_range(slot);
                    if let Some(test) = case.test(ast) {
                        walk!(test, new => case.set_test(ast, Some(new)));
                    }
                    changed |= self.walk_stmt_list(ast, case.consequent(ast));
                }
            }
            StmtData::TryStatement(s) => {
                changed |= self.walk_stmt_list(ast, s.block(ast).body(ast));
                if let Some(handler) = s.handler(ast) {
                    if let Some(param) = handler.param(ast) {
                        changed |= self.walk_binding_pattern(ast, param);
                    }
                    changed |= self.walk_stmt_list(ast, handler.body(ast).body(ast));
                }
                if let Some(finalizer) = s.finalizer(ast) {
                    changed |= self.walk_stmt_list(ast, finalizer.body(ast));
                }
            }
            StmtData::LabeledStatement(s) => {
                changed |= self.walk_stmt(ast, s.body(ast));
            }
            StmtData::WithStatement(s) => {
                walk!(s.object(ast), new => s.set_object(ast, new));
                changed |= self.walk_stmt(ast, s.body(ast));
            }
            _ => {}
        }
        changed
    }

    fn walk_jsx_element(&mut self, ast: &mut Ast<'_>, el: JsxElement) -> bool {
        let mut changed = false;
        for slot in el.opening_element(ast).attributes(ast).iter() {
            if self.replacements.is_empty() {
                break;
            }
            match ast.jsx_attribute_item_data(ast.get_node_in_sub_range(slot)) {
                JsxAttributeItemData::JsxAttribute(attr) => {
                    if let Some(value) = attr.value(ast) {
                        match ast.jsx_attribute_value_data(value) {
                            JsxAttributeValueData::JsxExpressionContainer(container) => {
                                if let JsxExpressionData::Expr(expr) =
                                    ast.jsx_expression_data(container.expression(ast))
                                {
                                    match self.walk_expr(ast, expr, 0) {
                                        Subst::Unchanged => {}
                                        Subst::Mutated => changed = true,
                                        Subst::Replaced(new) => {
                                            container.set_expression(ast, JsxExpression::Expr(new));
                                            changed = true;
                                        }
                                    }
                                }
                            }
                            JsxAttributeValueData::JsxElement(nested) => {
                                changed |= self.walk_jsx_element(ast, nested);
                            }
                            JsxAttributeValueData::JsxFragment(nested) => {
                                changed |= self.walk_jsx_children(ast, nested.children(ast));
                            }
                            JsxAttributeValueData::StringLiteral(_) => {}
                        }
                    }
                }
                JsxAttributeItemData::JsxSpreadAttribute(spread) => {
                    match self.walk_expr(ast, spread.argument(ast), 0) {
                        Subst::Unchanged => {}
                        Subst::Mutated => changed = true,
                        Subst::Replaced(new) => {
                            spread.set_argument(ast, new);
                            changed = true;
                        }
                    }
                }
            }
        }
        changed |= self.walk_jsx_children(ast, el.children(ast));
        changed
    }

    fn walk_jsx_children(&mut self, ast: &mut Ast<'_>, children: SubRange<JsxChild>) -> bool {
        let mut changed = false;
        for slot in children.iter() {
            if self.replacements.is_empty() {
                break;
            }
            match ast.jsx_child_data(ast.get_node_in_sub_range(slot)) {
                JsxChildData::JsxExpressionContainer(container) => {
                    if let JsxExpressionData::Expr(expr) =
                        ast.jsx_expression_data(container.expression(ast))
                    {
                        match self.walk_expr(ast, expr, 0) {
                            Subst::Unchanged => {}
                            Subst::Mutated => changed = true,
                            Subst::Replaced(new) => {
                                container.set_expression(ast, JsxExpression::Expr(new));
                                changed = true;
                            }
                        }
                    }
                }
                JsxChildData::JsxSpreadChild(spread) => {
                    match self.walk_expr(ast, spread.expression(ast), 0) {
                        Subst::Unchanged => {}
                        Subst::Mutated => changed = true,
                        Subst::Replaced(new) => {
                            spread.set_expression(ast, new);
                            changed = true;
                        }
                    }
                }
                JsxChildData::JsxElement(nested) => {
                    changed |= self.walk_jsx_element(ast, nested);
                }
                JsxChildData::JsxFragment(nested) => {
                    changed |= self.walk_jsx_children(ast, nested.children(ast));
                }
                JsxChildData::JsxText(_) => {}
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{
        minify_script_stable, minify_stable, minify_with_comments, no_mangle,
    };
    use crate::{CompressOptions, MinifierOptions};

    #[test]
    fn iife_multi_read_inline() {
        let opts = no_mangle();
        let default = MinifierOptions::default();

        let out = minify_stable(
            "function f(a){return function(a){work(a);return read(a)}(a)}",
            &opts,
        );
        assert_eq!(out, "function f(a){return work(a),read(a)}");

        let out = minify_stable(
            "function f(a){return function(a){work(a);return read(a)}(a)}",
            &default,
        );
        assert_eq!(out, "function f(n){return work(n),read(n)}");

        let out = minify_stable(
            "function f(a){a=1;return function(b){work(b);return read(b)}(a)}",
            &opts,
        );
        assert_eq!(out, "function f(a){return(b=>(work(b),read(b)))(a=1)}");

        let out = minify_stable(
            "function f(){return function(a){work(a);return read(a)}(get())}",
            &opts,
        );
        assert_eq!(out, "function f(){return(a=>(work(a),read(a)))(get())}");

        let out = minify_stable(
            "function f(){return function(a){work(a);return read(a)}(1)}",
            &opts,
        );
        assert_eq!(out, "function f(){return work(1),read(1)}");

        let out = minify_stable(
            "function f(){return function(a){work(a);return read(a)}(\"a very long string literal here\")}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(){return(a=>(work(a),read(a)))(\"a very long string literal here\")}"
        );

        let out = minify_stable(
            "function f(){return function(p){return delete p}(1)}",
            &opts,
        );
        assert_eq!(out, "function f(){return(p=>delete p)(1)}");

        let out = minify_with_comments(
            "function f(a){return/*#__NOINLINE__*/function(a){work(a);return read(a)}(a)}",
        );
        assert!(out.contains("/*#__NOINLINE__*/"));
        assert!(out.contains("=>"));

        let out = minify_stable(
            "function f(a){void function(x){work(x);return x}(a)}",
            &opts,
        );
        assert_eq!(out, "function f(a){work(a)}");
    }

    #[test]
    fn wrapper_call_inlining() {
        let opts = no_mangle();

        let out = minify_stable(
            "function f(x,y){function id(a,b){return b}return use(id(x,y),id(y,x))}",
            &opts,
        );
        assert_eq!(out, "function f(x,y){return use(y,x)}");

        let out = minify_stable(
            "function f(x,y){function id(a,b){return b}return use(id(eff(),y),id(x,y))}",
            &opts,
        );
        assert_eq!(out, "function f(x,y){return use((eff(),y),y)}");

        let out = minify_stable(
            "function f(x,o){function id(a,b){return b}return use(id(x,o.m)(),id(x,o.n)())}",
            &opts,
        );
        assert_eq!(out, "function f(x,o){return use((0,o.m)(),(0,o.n)())}");

        let out = minify_stable(
            "function f(x,y){function id(a,b){return b}return[id,id(x,y)]}",
            &opts,
        );
        assert!(out.contains("function id(a,b)"));

        let out = minify_stable(
            "function f(y){function first(a,b){return a}return use(first(y,eff()),first(y,1))}",
            &opts,
        );
        assert!(out.contains("function first(a,b)"));

        let out = minify_stable(
            "function f(){function first(a,b){return a}return use(first(1,eff()),first(2,0))}",
            &opts,
        );
        assert_eq!(out, "function f(){return use((eff(),1),2)}");

        let out = minify_stable(
            "function f(){function twice(a){return a+a}function id(a){return a}return[id(twice(1),eff()),id(twice(2))]}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(){function twice(a){return a+a}return[(eff(),twice(1)),twice(2)]}"
        );

        let out = minify_stable(
            "function f(){function id(a){return a}return[id(NaN,eff()),id(Infinity,eff())]}",
            &opts,
        );
        assert_eq!(out, "function f(){return[(eff(),0/0),(eff(),1/0)]}");

        let out = minify_stable(
            "function f(x){function id(a,b){return b}return use(id(x),id(x,1))}",
            &opts,
        );
        assert_eq!(out, "function f(x){return use(void 0,1)}");

        let out = minify_stable("function f(){function c(){return 1}return c()+c()}", &opts);
        assert_eq!(out, "function f(){return 2}");

        let out = minify_stable(
            "function f(){function a(){return(b()|0)+64|0}function b(){return c()|0}function c(){return 2084}return[a(),a()]}",
            &opts,
        );
        assert_eq!(out, "function f(){return[2148,2148]}");

        let out = minify_stable(
            "function f(){function loop(){return loop()}return[loop(),loop()]}",
            &opts,
        );
        assert!(out.contains("function loop()"));

        let keep_names = MinifierOptions {
            compress: Some(CompressOptions {
                keep_fn_names: true,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let out = minify_stable(
            "function f(x){function id(a,b){return b}const g=id(x,()=>1),h=id(x,()=>2);return[g,g,h,h]}",
            &keep_names,
        );
        assert_eq!(
            out,
            "function f(x){let g=(0,()=>1),h=(0,()=>2);return[g,g,h,h]}"
        );

        let out = minify_with_comments(
            "function f(x,y){function id(a,b){return b}return use(/*#__NOINLINE__*/id(x,y),id(y,x))}",
        );
        assert!(out.contains("/*#__NOINLINE__*/"));
    }

    #[test]
    fn void_body_iife_inlining() {
        let no_mangle = no_mangle();

        let output = minify_stable("(() => { a(); b(); })();", &no_mangle);
        assert_eq!(output, "a(),b();");

        let output = minify_stable("(function(x) { a(x); b(x); })(1);", &no_mangle);
        assert_eq!(output, "a(1),b(1);");

        let output = minify_stable("(() => {})();", &no_mangle);
        assert_eq!(output, "");

        let output = minify_stable("var x = (() => {})();", &no_mangle);
        assert_eq!(output, "var x=void 0;");

        let output = minify_stable("var x = (() => { a(); })();", &no_mangle);
        assert_eq!(output, "var x=void a();");

        let output = minify_stable("var x = (() => { 1; })();", &no_mangle);
        assert_eq!(output, "var x=void 0;");

        let output = minify_stable("function f(){return (()=>{a();b();})();}", &no_mangle);
        assert_eq!(output, "function f(){a(),b()}");

        let output = minify_script_stable("(() => { 'use strict'; a(); })();", &no_mangle);
        assert_eq!(output, "(()=>{\"use strict\";a()})();");

        let output = minify_stable("(function() { a(this); })();", &no_mangle);
        assert_eq!(output, "!function(){a(this)}();");

        let output = minify_stable(
            "(() => { return c--, c--, void c.toString(); })();",
            &no_mangle,
        );
        assert_eq!(output, "c--,c--,c.toString();");

        let output = minify_stable("/* @__PURE__ */ (function() { a(); })();", &no_mangle);
        assert_eq!(output, "");
    }

    #[test]
    fn nested_single_use_call_inlining() {
        let opts = no_mangle();
        let top_level = MinifierOptions {
            compress: Some(CompressOptions {
                top_level: true,
                ..CompressOptions::default()
            }),
            mangle: None,
        };

        let out = minify_stable(
            "function m(ctx){var re=/[a-z][A-Z]/;function hasWord(s){return re.test(s)}function words(s){return hasWord(s)?s.split(\" \"):[s]}return words}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(ctx){var re=/[a-z][A-Z]/;return function(s){return re.test(s)?s.split(\" \"):[s]}}"
        );

        let out = minify_stable(
            "function m(){var g=/[a-z]/g;function matchAll(e){return e.match(g)||[]}return function(e){return matchAll(e)}}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var g=/[a-z]/g;return function(e){return e.match(g)||[]}}"
        );

        let out = minify_stable(
            "function m(ctx){var re=/[a-z][A-Z]/;function hasWord(s){return re.test(s)}function words(s){return hasWord(s)?s.split(\" \"):[s]}return words(ctx)}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(ctx){var re=/[a-z][A-Z]/;return(s=>re.test(s)?s.split(\" \"):[s])(ctx)}"
        );

        let no_arrows = MinifierOptions {
            compress: Some(CompressOptions {
                arrows: false,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let out = minify_stable(
            "function m(){const fn=s=>s+1;function wrap(s){return fn(s)}return s=>wrap(s)}",
            &no_arrows,
        );
        assert_eq!(
            out,
            "function m(){let fn=s=>s+1;return s=>function(s){return fn(s)}(s)}"
        );

        let out = minify_stable(
            "function m(){const fn=s=>s+1;function wrap(s){return fn(s)}return function(s){return wrap(s)}}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){let fn=s=>s+1;return function(s){return(s=>fn(s))(s)}}"
        );

        let out = minify_stable(
            "function m(){function target(){return 1}function get(s){return use(target,s)}return function(s){return get(s)}}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){function target(){return 1}return function(s){return use(target,s)}}"
        );

        let out = minify_stable(
            "function m(){var re=/[a-z]/;function test(s){return re.test(s)}return class{static{use(test(\"b\"))}}}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=/[a-z]/;return class{static{use(re.test(\"b\"))}}}"
        );

        let out = minify_stable(
            "function m(){var re=/[a-z]/;function test(s){return re.test(s)}return class{p=test(\"a\")}}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=/[a-z]/;return class{p=re.test(\"a\")}}"
        );

        let out = minify_stable(
            "function m(){var re=/[a-z]/;class C extends(function(s){return re.test(s)})(\"a\"){}return 1}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=/[a-z]/;return(s=>re.test(s))(\"a\"),1}"
        );

        let out = minify_stable(
            "function m(ctx=1){var re=/[a-z]/;return function(s){return(s=>re.test(s))(s)?s.split(\" \"):[s]}}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(ctx=1){var re=/[a-z]/;return function(s){return re.test(s)?s.split(\" \"):[s]}}"
        );

        let out = minify_stable(
            "var re=/[a-z]/;export default function(s){return(s=>re.test(s))(s)?s.split(\" \"):[s]}",
            &top_level,
        );
        assert_eq!(
            out,
            "var re=/[a-z]/;export default function(s){return re.test(s)?s.split(\" \"):[s]}"
        );

        let out = minify_stable(
            "var re=/[a-z]/;export default(s=>re.test(s))(\"a\");",
            &top_level,
        );
        assert_eq!(out, "var re=/[a-z]/;export default(s=>re.test(s))(\"a\");");

        let out = minify_stable(
            "function m(){var Box=(function(){function Box(){this.a=1}Box.prototype.v=function(){};return Box})();var box=new Box();function reset(key){box=new Box(key)}var validate=function(key){if(key)reset(key);box.v()};var C=(function(){function C(){validate()}return C})();return C}",
            &opts,
        );
        assert!(out.contains("new Box(key)"));

        let out = minify_stable(
            "function m(){var re=/[a-z]/;function f(flag){return flag&&re.test(\"a\")}return function(){return f(0)}}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=/[a-z]/;return function(){return(flag=>flag&&re.test(\"a\"))(0)}}"
        );

        let out = minify_stable(
            "function m(x){var re=/[a-z]/;function f(a){return typeof re===\"object\"?a:x}return function(){return f(x)}}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(x){var re=/[a-z]/;return function(){return(a=>\"object\"==typeof re?a:x)(x)}}"
        );

        let out = minify_stable(
            "function m(){var re=make();return(function(){return function(){return re.test(\"x\")}})()}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=make();return function(){return re.test(\"x\")}}"
        );

        let out = minify_stable(
            "function m(){var re=make();return(()=>()=>re.test(\"x\"))()}",
            &opts,
        );
        assert_eq!(out, "function m(){var re=make();return()=>re.test(\"x\")}");

        let out = minify_stable(
            "function m(){var re=make();return(function(){return class{p=re.test(\"x\")}})()}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=make();return class{p=re.test(\"x\")}}"
        );

        let out = minify_stable(
            "function m(){var re=make();return(function(){return class{static{use(re.test(\"x\"))}}})()}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=make();return class{static{use(re.test(\"x\"))}}}"
        );

        let out = minify_stable(
            "function m(){var re=make();return(function(){return class extends re.Base{}})()}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=make();return(()=>class extends re.Base{})()}"
        );

        let out = minify_stable(
            "function m(){return(function(){return function(){var re=make();return(function(){return re.test(\"x\")})()}})()}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){return function(){var re=make();return(()=>re.test(\"x\"))()}}"
        );

        let out = minify_stable(
            "function m(){return(function(){return class{static{var re=make();use((function(){return re.test(\"x\")})())}}})()}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){return class{static{var re=make();use((()=>re.test(\"x\"))())}}}"
        );

        let out = minify_stable(
            "function m(){const fn=s=>s+1;return(function(){return()=>fn(1)})()}",
            &no_arrows,
        );
        assert_eq!(
            out,
            "function m(){let fn=s=>s+1;return function(){return()=>fn(1)}()}"
        );

        let out = minify_stable(
            "function m(){var re=make();(function(){return function(){return re.test(\"x\")}})();return 1}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=make();return(()=>function(){return re.test(\"x\")})(),1}"
        );
    }
}
