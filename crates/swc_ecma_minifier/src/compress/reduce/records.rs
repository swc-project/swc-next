//! Non-escaping constant record propagation (`reduce_vars`) during reduction.
//!
//! Tracks never-reassigned local object literals with static own data
//! properties whose values are compile-time constants, verifies that every live
//! use is a read-only non-optional property access for a known key, and
//! replaces those reads with their constant values while removing the record
//! declaration.
//!
//! ```js
//! // Before
//! function f() {
//!   const o = { x: 1, y: 2 };
//!   return o.y + o.x;
//! }
//!
//! // After
//! function f() {
//!   return 3;
//! }
//! ```

use std::{borrow::Cow, cmp::Reverse};

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    ArrowFunctionExpression, Ast, BlockStatement, CatchClause, Class, ClassBody, Decorator,
    ExportDefaultDeclaration, ExprData, ForInStatement, ForOfStatement, ForStatement,
    FormalParameters, Function, FunctionBody, IdentifierReference, MemberExpression, NodeId,
    NodeKind, NodeKindData, ObjectExpression, ObjectProperty, ObjectPropertyKindData,
    PropertyKeyData, PropertyKind, ScopeId, SimpleAssignmentTarget, SimpleAssignmentTargetData,
    StaticBlock, SwitchStatement, SymbolId, UnaryExpression, UnaryOperator, VariableDeclarator,
    Visit, VisitWith, WithStatement,
};
use swc_next_ecma_semantic::{Declaration, ReferenceId, Semantic, SymbolFlags};

use super::{
    Constant, Context, Declarations, Declarator, Reduction, References, cost,
    eval::Eval,
    reads_follow,
    unused::{Container, UnusedState},
};
use crate::{
    compress::{
        annotations::{has_annotation, has_annotation_before},
        fold::value_to_property_key,
        order::{Extent, TreeOrder},
        value::{Value, skip_parentheses},
    },
    id_set::IdSet,
};

/// Why a `RecordCandidate` could not be inlined on its previous inspection,
/// allowing `inline_records` to skip re-evaluating it until the blocking
/// condition can change.
#[derive(Clone, Copy, Default)]
enum RecordBlocked {
    #[default]
    None,
    /// Blocked by a specific live reference (non-read-only, escaped, mutated,
    /// unknown property, etc.). Cannot succeed until `ref_id` is removed.
    Ref(ReferenceId),
    /// Blocked by a pending constant evaluation on a property key/value or
    /// computed member key. Cannot succeed until more values are inlined or
    /// more references are removed.
    Pending { inlined: u32, removed: u32 },
    /// Blocked by size cost. Cannot succeed until a live use is removed.
    LiveCount(u32),
}

/// A local variable initialized with an object literal whose properties may all
/// evaluate to compile-time constants.
#[derive(Clone, Copy)]
pub(super) struct RecordCandidate {
    /// The `var` declaration that holds the declarator, which must be in
    /// `Declarations::top_level`.
    holder: Option<NodeId>,
    declarator: VariableDeclarator,
    extent: Extent,
    symbol: SymbolId,
    binding: NodeId,
    scope: ScopeId,
    object: ObjectExpression,
    blocked: RecordBlocked,
}

enum KeyEval<'a> {
    Static(Cow<'a, [u8]>),
    Pending,
    Never,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PropEval {
    Ready,
    Pending,
    Never,
}

struct ReadyRecord<'a> {
    candidate: RecordCandidate,
    live: Vec<ReferenceId>,
    props: FxHashMap<Cow<'a, [u8]>, Value<'a>>,
    decl_props_savings: usize,
}

impl Reduction {
    /// Records `symbol` as a constant record candidate if `object` is a
    /// non-empty object literal with only static/constant-looking own data
    /// properties (no spreads, methods, accessors, or `"__proto__"`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn try_push_record_candidate(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        holder: Option<NodeId>,
        symbol: SymbolId,
        declaration: Declaration,
        declarator: Declarator,
        object: ObjectExpression,
    ) {
        let properties = object.properties(ast);
        if properties.is_empty() {
            return;
        }
        if !ast.comments().is_empty() {
            let removed = ast.span(declarator.node.node_id());
            let start = ast.span(declarator.holder.node_id()).start;
            if has_annotation(ast, removed) || has_annotation_before(ast, start) {
                return;
            }
        }
        for id in properties.iter() {
            let ObjectPropertyKindData::ObjectProperty(property) =
                ast.object_property_kind_data(ast.get_node_in_sub_range(id))
            else {
                return;
            };
            if property.kind(ast) != PropertyKind::Init || property.method(ast) {
                return;
            }
            if !self.record_property_key_may_be_constant(ast, context, declarations, property) {
                return;
            }
            if !self.may_become_constant_init(ast, context, declarations, property.value(ast)) {
                return;
            }
        }
        self.record_candidate_symbols.insert(symbol);
        self.record_candidates.push(RecordCandidate {
            holder,
            declarator: declarator.node,
            extent: declarator.extent,
            symbol,
            binding: declaration.node,
            scope: declaration.scope,
            object,
            blocked: RecordBlocked::None,
        });
    }

    fn record_property_key_may_be_constant(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        property: ObjectProperty,
    ) -> bool {
        let key = property.key(ast);
        if !property.computed(ast) {
            match ast.property_key_data(key) {
                PropertyKeyData::IdentifierName(name) => {
                    ast.get_utf8(name.name(ast)) != "__proto__"
                }
                PropertyKeyData::Expr(expr) => match ast.expr_data(expr) {
                    ExprData::StringLiteral(literal) => {
                        ast.get_wtf8(literal.value(ast)).as_bytes() != b"__proto__"
                    }
                    ExprData::NumericLiteral(_) => true,
                    _ => false,
                },
            }
        } else if let PropertyKeyData::Expr(expr) = ast.property_key_data(key) {
            if let ExprData::StringLiteral(literal) = ast.expr_data(skip_parentheses(ast, expr))
                && ast.get_wtf8(literal.value(ast)).as_bytes() == b"__proto__"
            {
                return false;
            }
            self.may_become_constant_init(ast, context, declarations, expr)
        } else {
            false
        }
    }

    /// Clears cached blocking reasons on remaining record candidates when
    /// dormant written inline candidates are promoted.
    pub(super) fn unblock_record_candidates(&mut self) {
        for candidate in &mut self.record_candidates {
            candidate.blocked = RecordBlocked::None;
        }
    }

    /// Populates `record_candidate_reads` and collects any scalar or record
    /// bindings whose initializers depend on a record candidate's properties
    /// (for example `const z = o.x + 1` or `const p = { y: o.x }`).
    ///
    /// Runs only when at least one `RecordCandidate` was collected.
    #[cold]
    #[inline(never)]
    pub(super) fn finish_record_candidates(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        self.has_record_candidates = true;
        let semantic = context.semantic;
        let order = context.order;
        let mut added_from = 0usize;
        let mut read_positions = Vec::new();
        loop {
            read_positions.clear();
            let mut has_unnumbered = false;
            for candidate in &self.record_candidates[added_from..] {
                let symbol = candidate.symbol;
                for &use_id in semantic.uses(symbol) {
                    let reference = semantic.reference(use_id);
                    if reference.symbol == Some(symbol)
                        && ast.node_kind(reference.node) == NodeKind::IdentifierReference
                    {
                        self.record_candidate_reads.insert(reference.node);
                        let pos = order.start(reference.node);
                        if pos == 0 {
                            has_unnumbered = true;
                        } else {
                            read_positions.push(pos);
                        }
                    }
                }
            }
            added_from = self.record_candidates.len();
            if has_unnumbered {
                for symbol in semantic.symbol_ids() {
                    if self.skip_record_dependent_symbol(semantic, context, symbol) {
                        continue;
                    }
                    let mut iter = semantic.declarations(symbol);
                    let (Some(declaration), None) = (iter.next(), iter.next()) else {
                        continue;
                    };
                    let Some(declarator) = declarations.statement(symbol, declaration.node) else {
                        continue;
                    };
                    self.try_push_inline_candidate(
                        ast,
                        context,
                        declarations,
                        symbol,
                        declaration,
                        declarator,
                    );
                }
            } else if !read_positions.is_empty() {
                read_positions.sort_unstable();
                read_positions.dedup();
                let min_pos = read_positions[0];
                let max_pos = *read_positions.last().unwrap();
                // `declarator_list` is populated in post-order of `extent.end`,
                // so all entries before `start_idx` end at or before `min_pos`.
                let start_idx = declarations
                    .declarator_list
                    .partition_point(|(_, _, declarator)| declarator.extent.end <= min_pos);
                let mut cursor = 0usize;
                for &(symbol, binding, declarator) in &declarations.declarator_list[start_idx..] {
                    if declarator.in_loop_head || declarator.init.is_none() {
                        continue;
                    }
                    let extent = declarator.extent;
                    if extent.start > max_pos {
                        continue;
                    }
                    let contains_read = if cursor < read_positions.len()
                        && (cursor == 0 || read_positions[cursor - 1] < extent.start)
                    {
                        while cursor < read_positions.len() && read_positions[cursor] < extent.start
                        {
                            cursor += 1;
                        }
                        read_positions
                            .get(cursor)
                            .is_some_and(|&pos| pos < extent.end)
                    } else {
                        let idx = read_positions.partition_point(|&pos| pos < extent.start);
                        read_positions.get(idx).is_some_and(|&pos| pos < extent.end)
                    };
                    if !contains_read {
                        continue;
                    }
                    self.try_finish_record_dependent_declarator(
                        ast,
                        context,
                        declarations,
                        symbol,
                        binding,
                        declarator,
                    );
                }
                if !declarations.overflow_declarators.is_empty() {
                    for (&binding, &declarator) in &declarations.overflow_declarators {
                        let Some(declarator) = declarator else {
                            continue;
                        };
                        if declarator.in_loop_head || declarator.init.is_none() {
                            continue;
                        }
                        let extent = declarator.extent;
                        if extent.end <= min_pos || extent.start > max_pos {
                            continue;
                        }
                        let idx = read_positions.partition_point(|&pos| pos < extent.start);
                        if !read_positions.get(idx).is_some_and(|&pos| pos < extent.end) {
                            continue;
                        }
                        if let Some(symbol) = semantic.symbol_of(binding) {
                            self.try_finish_record_dependent_declarator(
                                ast,
                                context,
                                declarations,
                                symbol,
                                binding,
                                declarator,
                            );
                        }
                    }
                }
            }
            if self.record_candidates.len() == added_from {
                break;
            }
        }
        crate::compress::sort_by_u32_key(&mut self.record_candidates, |candidate| {
            candidate.extent.start
        });
    }

    #[inline]
    fn skip_record_dependent_symbol(
        &self,
        semantic: &Semantic<'_>,
        context: &Context<'_, '_>,
        symbol: SymbolId,
    ) -> bool {
        if self.inline_candidate_symbols.contains(symbol)
            || self.record_candidate_symbols.contains(symbol)
            || self
                .dormant_written
                .as_ref()
                .is_some_and(|dormant| dormant.symbols.contains(symbol))
        {
            return true;
        }
        let flags = semantic.symbol_flags(symbol);
        !flags.intersects(
            SymbolFlags::FUNCTION_SCOPED_VAR
                | SymbolFlags::BLOCK_SCOPED_VAR
                | SymbolFlags::CONST_VAR,
        ) || flags.intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
            || !context.in_function.contains(symbol)
            || semantic.uses(symbol).is_empty()
    }

    fn try_finish_record_dependent_declarator(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
        binding: NodeId,
        declarator: Declarator,
    ) {
        let semantic = context.semantic;
        if self.skip_record_dependent_symbol(semantic, context, symbol) {
            return;
        }
        let mut iter = semantic.declarations(symbol);
        let (Some(declaration), None) = (iter.next(), iter.next()) else {
            return;
        };
        if declaration.node != binding {
            return;
        }
        self.try_push_inline_candidate(ast, context, declarations, symbol, declaration, declarator);
    }

    fn drop_record_candidate(&mut self, semantic: &Semantic<'_>, symbol: SymbolId) {
        self.record_candidate_symbols.remove(symbol);
        for &use_id in semantic.uses(symbol) {
            let reference = semantic.reference(use_id);
            if reference.symbol == Some(symbol) {
                self.record_candidate_reads.remove(reference.node);
            }
        }
    }

    /// Propagates constant property reads from non-escaping local constant
    /// records and removes their declarations. Returns whether any record was
    /// propagated.
    pub(super) fn inline_records<'a>(
        &mut self,
        ast: &mut Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) -> bool {
        if self.record_candidates.is_empty() {
            return false;
        }
        let semantic = context.semantic;
        let order = context.order;
        let can_remove_more = context.options.dead_code && !self.pending_branches.is_empty();
        let inlined_len = self.inlined.len() as u32;
        let removed_count = self.removed_count as u32;
        let candidates = std::mem::take(&mut self.record_candidates);
        let mut next_candidates = Vec::new();
        let mut ready_records: Vec<ReadyRecord<'a>> = Vec::new();

        for mut candidate in candidates {
            let RecordCandidate {
                holder,
                extent,
                symbol,
                scope,
                object,
                blocked,
                ..
            } = candidate;
            if self.removed_symbols.contains(symbol) || self.inlined_symbols.contains(symbol) {
                self.drop_record_candidate(semantic, symbol);
                continue;
            }
            if holder.is_some_and(|holder| !declarations.top_level.contains(holder)) {
                next_candidates.push(candidate);
                continue;
            }
            let (still_blocked, can_unblock) = match blocked {
                RecordBlocked::None => (false, true),
                RecordBlocked::Ref(ref_id) => (!self.is_removed(ref_id), can_remove_more),
                RecordBlocked::Pending { inlined, removed } => {
                    (inlined == inlined_len && removed == removed_count, true)
                }
                RecordBlocked::LiveCount(prev_live) => (
                    self.live_use_count(semantic, symbol) >= prev_live as usize,
                    can_remove_more,
                ),
            };
            if still_blocked {
                if can_unblock {
                    next_candidates.push(candidate);
                } else {
                    self.drop_record_candidate(semantic, symbol);
                }
                continue;
            }
            candidate.blocked = RecordBlocked::None;

            let live: Vec<ReferenceId> = if self.removed_count == 0 {
                semantic.uses(symbol).to_vec()
            } else {
                self.live_uses(semantic, symbol).collect()
            };
            if live.is_empty() {
                self.drop_record_candidate(semantic, symbol);
                continue;
            }
            let bad_ref = live.iter().copied().find(|&id| {
                let reference = semantic.reference(id);
                !(reference.symbol == Some(symbol)
                    && reference.flags.is_read_only()
                    && !declarations.deleted.contains(reference.node)
                    && ast.node_kind(reference.node) == NodeKind::IdentifierReference)
            });
            if let Some(bad_ref) = bad_ref {
                if can_remove_more {
                    candidate.blocked = RecordBlocked::Ref(bad_ref);
                    next_candidates.push(candidate);
                } else {
                    self.drop_record_candidate(semantic, symbol);
                }
                continue;
            }
            if !reads_follow(
                ast,
                context,
                self.moved.targets_lookup(),
                &self.removed_references,
                &live,
                symbol,
                scope,
                extent,
            ) {
                next_candidates.push(candidate);
                continue;
            }

            let mut props = FxHashMap::default();
            let mut decl_props_savings = 0usize;
            let mut prop_state = PropEval::Ready;
            for (index, id) in object.properties(ast).iter().enumerate() {
                let ObjectPropertyKindData::ObjectProperty(property) =
                    ast.object_property_kind_data(ast.get_node_in_sub_range(id))
                else {
                    prop_state = PropEval::Never;
                    break;
                };
                if property.kind(ast) != PropertyKind::Init || property.method(ast) {
                    prop_state = PropEval::Never;
                    break;
                }
                let key = match self.evaluate_object_key(ast, context, declarations, property) {
                    KeyEval::Static(bytes) => {
                        if bytes.as_ref() == b"__proto__" {
                            prop_state = PropEval::Never;
                            break;
                        }
                        bytes
                    }
                    KeyEval::Pending => {
                        prop_state = PropEval::Pending;
                        continue;
                    }
                    KeyEval::Never => {
                        prop_state = PropEval::Never;
                        break;
                    }
                };
                match self.eval(
                    ast,
                    context,
                    declarations,
                    property.value(ast),
                    super::eval::EvalMode::new(true, true, false),
                ) {
                    Eval::Constant(value) => {
                        let Some(val_cost) = cost(value, context.options.booleans) else {
                            prop_state = PropEval::Never;
                            break;
                        };
                        decl_props_savings = decl_props_savings
                            .saturating_add(usize::from(index > 0) + key.len() + 1 + val_cost);
                        props.insert(key, value);
                    }
                    Eval::Pending => {
                        prop_state = PropEval::Pending;
                    }
                    Eval::Never => {
                        prop_state = PropEval::Never;
                        break;
                    }
                }
            }
            match prop_state {
                PropEval::Ready => {
                    ready_records.push(ReadyRecord {
                        candidate,
                        live,
                        props,
                        decl_props_savings,
                    });
                }
                PropEval::Pending => {
                    candidate.blocked = RecordBlocked::Pending {
                        inlined: inlined_len,
                        removed: removed_count,
                    };
                    next_candidates.push(candidate);
                }
                PropEval::Never => {
                    self.drop_record_candidate(semantic, symbol);
                }
            }
        }

        if ready_records.is_empty() {
            self.has_record_candidates = !next_candidates.is_empty();
            self.record_candidates = next_candidates;
            return false;
        }

        // Targeted lazy walk over only the live references' enclosing scopes,
        // pruning subtrees that cannot contain any target reference via `TreeOrder`.
        let mut target_refs = FxHashMap::default();
        let mut target_positions = Vec::new();
        let mut has_unnumbered = false;
        let mut scopes: Vec<(Extent, NodeId)> = Vec::new();
        for (idx, record) in ready_records.iter().enumerate() {
            for &id in &record.live {
                let reference = semantic.reference(id);
                target_refs.insert(reference.node, (idx, id));
                let pos = order.start(reference.node);
                if pos == 0 {
                    has_unnumbered = true;
                } else {
                    target_positions.push(pos);
                }
                let scope_node = scope_walk_node(ast, semantic, reference.scope)
                    .unwrap_or_else(|| semantic.scope(record.candidate.scope).node);
                scopes.push((order.extent(scope_node), scope_node));
            }
        }
        if has_unnumbered {
            target_positions.clear();
        } else {
            target_positions.sort_unstable();
            target_positions.dedup();
        }
        scopes.sort_unstable_by_key(|&(extent, _)| (extent.start, Reverse(extent.end)));

        let mut visitor = RecordUseVisitor {
            ast,
            order,
            record_candidate_reads: &self.record_candidate_reads,
            target_positions: &target_positions,
            target_refs: &target_refs,
            rejected: vec![None; ready_records.len()],
            reads: vec![Vec::new(); ready_records.len()],
        };
        let mut covered: Option<Extent> = None;
        let mut visited_zero = Vec::new();
        for (extent, scope_node) in scopes {
            if extent.start == 0 {
                if visited_zero.contains(&scope_node) {
                    continue;
                }
                visited_zero.push(scope_node);
            } else if covered.is_some_and(|prev| prev.contains(extent)) {
                continue;
            } else {
                covered = Some(extent);
            }
            visit_scope_node(ast, scope_node, &mut visitor);
        }
        let rejected = visitor.rejected;
        let all_reads = visitor.reads;

        let mut changed = false;
        for (idx, record) in ready_records.into_iter().enumerate() {
            let mut candidate = record.candidate;
            let blocked_ref = rejected[idx].or_else(|| {
                (all_reads[idx].len() != record.live.len()).then(|| {
                    record
                        .live
                        .iter()
                        .copied()
                        .find(|&id| !all_reads[idx].iter().any(|&(_, read_id)| read_id == id))
                        .unwrap_or(record.live[0])
                })
            });
            if let Some(bad_ref) = blocked_ref {
                if can_remove_more {
                    candidate.blocked = RecordBlocked::Ref(bad_ref);
                    next_candidates.push(candidate);
                } else {
                    self.drop_record_candidate(semantic, candidate.symbol);
                }
                continue;
            }
            let name_len = (context.name_length)(ast, candidate.binding);
            let decl_savings = name_len
                .saturating_add(4)
                .saturating_add(record.decl_props_savings);
            let mut total_read_cost = 0usize;
            let mut total_inlined_cost = 0usize;
            let mut resolved = Vec::with_capacity(all_reads[idx].len());
            let mut read_state = PropEval::Ready;
            let mut failed_ref = None;
            for &(member, ref_id) in &all_reads[idx] {
                let key = match self.evaluate_member_key(ast, context, declarations, member) {
                    KeyEval::Static(bytes) => {
                        if bytes.as_ref() == b"__proto__" {
                            read_state = PropEval::Never;
                            failed_ref = Some(ref_id);
                            break;
                        }
                        bytes
                    }
                    KeyEval::Pending => {
                        read_state = PropEval::Pending;
                        break;
                    }
                    KeyEval::Never => {
                        read_state = PropEval::Never;
                        failed_ref = Some(ref_id);
                        break;
                    }
                };
                let Some(&val) = record.props.get(key.as_ref()) else {
                    read_state = PropEval::Never;
                    failed_ref = Some(ref_id);
                    break;
                };
                let Some(val_cost) = cost(val, context.options.booleans) else {
                    read_state = PropEval::Never;
                    failed_ref = Some(ref_id);
                    break;
                };
                total_read_cost = total_read_cost.saturating_add(name_len + 1 + key.len());
                total_inlined_cost = total_inlined_cost.saturating_add(val_cost);
                resolved.push((member, val, ref_id));
            }
            match read_state {
                PropEval::Pending => {
                    candidate.blocked = RecordBlocked::Pending {
                        inlined: inlined_len,
                        removed: removed_count,
                    };
                    next_candidates.push(candidate);
                    continue;
                }
                PropEval::Never => {
                    if can_remove_more {
                        if let Some(ref_id) = failed_ref {
                            candidate.blocked = RecordBlocked::Ref(ref_id);
                        }
                        next_candidates.push(candidate);
                    } else {
                        self.drop_record_candidate(semantic, candidate.symbol);
                    }
                    continue;
                }
                PropEval::Ready => {}
            }
            if total_inlined_cost > total_read_cost.saturating_add(decl_savings) {
                if can_remove_more {
                    candidate.blocked = RecordBlocked::LiveCount(record.live.len() as u32);
                    next_candidates.push(candidate);
                } else {
                    self.drop_record_candidate(semantic, candidate.symbol);
                }
                continue;
            }

            self.removed.insert(candidate.binding);
            self.constant_bindings.insert(candidate.binding);
            self.inlined_symbols.insert(candidate.symbol);
            self.drop_record_candidate(semantic, candidate.symbol);
            if let Some(state) = self.unused_states.get_mut(candidate.symbol.index()) {
                *state = UnusedState::None;
            }
            self.has_inlined_members = true;
            changed = true;

            let mut ready = std::mem::take(&mut self.ready);
            for (member, val, ref_id) in resolved {
                let constant = match val {
                    Value::Undefined => Constant::Undefined,
                    Value::Null => Constant::Null,
                    Value::Boolean(value) => Constant::Boolean(value),
                    Value::Number(value) => Constant::Number(value),
                    Value::String(value) => Constant::String(ast.add_wtf8(value)),
                    Value::BigInt => unreachable!(),
                };
                let node = member.node_id();
                self.inlined.insert(node, constant);
                if self.inlined_set.insert(node) {
                    // The tree order numbers the read of the receiver.
                    self.inlined_order
                        .push(context.semantic.reference(ref_id).node);
                }
                if member.computed(ast)
                    && let PropertyKeyData::Expr(key_expr) =
                        ast.property_key_data(member.property(ast))
                    && !matches!(
                        ast.expr_data(key_expr),
                        ExprData::StringLiteral(_)
                            | ExprData::NumericLiteral(_)
                            | ExprData::BooleanLiteral(_)
                            | ExprData::NullLiteral(_)
                    )
                {
                    let mut finder = References {
                        ast,
                        semantic,
                        found: Vec::new(),
                    };
                    key_expr.visit_with(&mut finder);
                    for id in finder.found {
                        self.remove_reference(context, id, &mut ready);
                    }
                }
            }
            for id in record.live {
                self.remove_reference(context, id, &mut ready);
            }
            self.remove_references(
                ast,
                context,
                Container::Declarator(candidate.declarator),
                &mut ready,
            );
            self.ready = ready;
        }

        self.has_record_candidates = !next_candidates.is_empty();
        self.record_candidates = next_candidates;
        changed
    }

    fn evaluate_object_key<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        property: ObjectProperty,
    ) -> KeyEval<'a> {
        let key = property.key(ast);
        if !property.computed(ast) {
            match ast.property_key_data(key) {
                PropertyKeyData::IdentifierName(name) => {
                    KeyEval::Static(Cow::Borrowed(ast.get_utf8(name.name(ast)).as_bytes()))
                }
                PropertyKeyData::Expr(expr) => match ast.expr_data(expr) {
                    ExprData::StringLiteral(literal) => {
                        KeyEval::Static(Cow::Borrowed(ast.get_wtf8(literal.value(ast)).as_bytes()))
                    }
                    ExprData::NumericLiteral(literal) => {
                        match value_to_property_key(Value::Number(literal.value(ast))) {
                            Some(static_key) => {
                                KeyEval::Static(Cow::Owned(static_key.as_bytes().to_vec()))
                            }
                            None => KeyEval::Never,
                        }
                    }
                    _ => KeyEval::Never,
                },
            }
        } else if let PropertyKeyData::Expr(expr) = ast.property_key_data(key) {
            match self.eval(
                ast,
                context,
                declarations,
                expr,
                super::eval::EvalMode::new(true, true, false),
            ) {
                Eval::Constant(value) => match value_to_property_key(value) {
                    Some(static_key) => KeyEval::Static(Cow::Owned(static_key.as_bytes().to_vec())),
                    None => KeyEval::Never,
                },
                Eval::Pending => KeyEval::Pending,
                Eval::Never => KeyEval::Never,
            }
        } else {
            KeyEval::Never
        }
    }

    fn evaluate_member_key<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        member: MemberExpression,
    ) -> KeyEval<'a> {
        match ast.property_key_data(member.property(ast)) {
            PropertyKeyData::IdentifierName(name) if !member.computed(ast) => {
                KeyEval::Static(Cow::Borrowed(ast.get_utf8(name.name(ast)).as_bytes()))
            }
            PropertyKeyData::Expr(expr) if member.computed(ast) => {
                match self.eval(
                    ast,
                    context,
                    declarations,
                    expr,
                    super::eval::EvalMode::new(true, true, false),
                ) {
                    Eval::Constant(value) => match value_to_property_key(value) {
                        Some(static_key) => {
                            KeyEval::Static(Cow::Owned(static_key.as_bytes().to_vec()))
                        }
                        None => KeyEval::Never,
                    },
                    Eval::Pending => KeyEval::Pending,
                    Eval::Never => KeyEval::Never,
                }
            }
            _ => KeyEval::Never,
        }
    }
}

/// Visits enclosing reference scopes (pruned by `TreeOrder`) to verify that
/// every live use of a record binding appears exclusively as the unwrapped
/// object of a read-only, non-optional `MemberExpression`.
struct RecordUseVisitor<'a, 'b> {
    ast: &'b Ast<'a>,
    order: &'b TreeOrder,
    record_candidate_reads: &'b IdSet<NodeId>,
    target_positions: &'b [u32],
    target_refs: &'b FxHashMap<NodeId, (usize, ReferenceId)>,
    rejected: Vec<Option<ReferenceId>>,
    reads: Vec<Vec<(MemberExpression, ReferenceId)>>,
}

impl RecordUseVisitor<'_, '_> {
    #[inline]
    fn has_target_in(&self, node: NodeId) -> bool {
        if self.target_positions.is_empty() {
            return true;
        }
        let extent = self.order.extent(node);
        if extent.start == 0 {
            return true;
        }
        let idx = self
            .target_positions
            .partition_point(|&pos| pos < extent.start);
        self.target_positions
            .get(idx)
            .is_some_and(|&pos| pos < extent.end)
    }
}

impl<'a> Visit<'a> for RecordUseVisitor<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    #[inline]
    fn visit_function(&mut self, node: Function) {
        if self.has_target_in(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_arrow_function_expression(&mut self, node: ArrowFunctionExpression) {
        if self.has_target_in(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_function_body(&mut self, node: FunctionBody) {
        if self.has_target_in(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_block_statement(&mut self, node: BlockStatement) {
        if self.has_target_in(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_static_block(&mut self, node: StaticBlock) {
        if self.has_target_in(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_class(&mut self, node: Class) {
        if self.has_target_in(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_class_body(&mut self, node: ClassBody) {
        if self.has_target_in(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_for_statement(&mut self, node: ForStatement) {
        if self.has_target_in(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_for_in_statement(&mut self, node: ForInStatement) {
        if self.has_target_in(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_for_of_statement(&mut self, node: ForOfStatement) {
        if self.has_target_in(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_switch_statement(&mut self, node: SwitchStatement) {
        if self.has_target_in(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_with_statement(&mut self, node: WithStatement) {
        if self.has_target_in(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_catch_clause(&mut self, node: CatchClause) {
        if self.has_target_in(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_formal_parameters(&mut self, node: FormalParameters) {
        if self.has_target_in(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_decorator(&mut self, node: Decorator) {
        if self.has_target_in(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_export_default_declaration(&mut self, node: ExportDefaultDeclaration) {
        if self.has_target_in(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    fn visit_member_expression(&mut self, member: MemberExpression) {
        if !member.optional(self.ast) {
            let object = skip_parentheses(self.ast, member.object(self.ast));
            if let ExprData::IdentifierReference(_) = self.ast.expr_data(object) {
                let obj_id = object.node_id();
                if self.record_candidate_reads.contains(obj_id)
                    && let Some(&(idx, ref_id)) = self.target_refs.get(&obj_id)
                {
                    if self.rejected[idx].is_none() {
                        self.reads[idx].push((member, ref_id));
                    }
                    if member.computed(self.ast) {
                        member.property(self.ast).visit_with(self);
                    }
                    return;
                }
            }
        }
        member.visit_children_with(self);
    }

    fn visit_simple_assignment_target(&mut self, node: SimpleAssignmentTarget) {
        match self.ast.simple_assignment_target_data(node) {
            // Assignment, update, destructuring, and `for..in`/`for..of` targets
            // mutate the property; visit children directly so `o.x` is not
            // accepted as a read-only member access.
            SimpleAssignmentTargetData::MemberExpression(member) => {
                member.visit_children_with(self);
            }
            _ => node.visit_children_with(self),
        }
    }

    fn visit_unary_expression(&mut self, node: UnaryExpression) {
        if node.operator(self.ast) == UnaryOperator::Delete
            && let ExprData::MemberExpression(member) = self
                .ast
                .expr_data(skip_parentheses(self.ast, node.argument(self.ast)))
        {
            // `delete o.x` mutates the object; do not accept `o.x` as a read.
            member.visit_children_with(self);
            return;
        }
        node.visit_children_with(self);
    }

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        let id = node.node_id();
        if self.record_candidate_reads.contains(id)
            && let Some(&(idx, ref_id)) = self.target_refs.get(&id)
        {
            self.rejected[idx].get_or_insert(ref_id);
        }
    }
}

fn scope_walk_node(ast: &Ast<'_>, semantic: &Semantic<'_>, mut scope: ScopeId) -> Option<NodeId> {
    loop {
        let info = semantic.scope(scope);
        let node = info.node;
        if matches!(
            ast.node_kind(node),
            NodeKind::Program
                | NodeKind::Function
                | NodeKind::FunctionBody
                | NodeKind::ArrowFunctionExpression
                | NodeKind::BlockStatement
                | NodeKind::StaticBlock
                | NodeKind::CatchClause
                | NodeKind::ForStatement
                | NodeKind::ForInStatement
                | NodeKind::ForOfStatement
                | NodeKind::SwitchStatement
                | NodeKind::WithStatement
                | NodeKind::Class
                | NodeKind::ClassBody
        ) {
            return Some(node);
        }
        scope = info.parent?;
    }
}

fn visit_scope_node<'a>(ast: &Ast<'a>, scope_node: NodeId, visitor: &mut RecordUseVisitor<'a, '_>) {
    match ast.kind_data(scope_node) {
        NodeKindData::Program(node) => node.visit_with(visitor),
        NodeKindData::Function(node) => node.visit_with(visitor),
        NodeKindData::FunctionBody(node) => node.visit_with(visitor),
        NodeKindData::ArrowFunctionExpression(node) => node.visit_with(visitor),
        NodeKindData::BlockStatement(node) => node.visit_with(visitor),
        NodeKindData::StaticBlock(node) => node.visit_with(visitor),
        NodeKindData::CatchClause(node) => node.visit_with(visitor),
        NodeKindData::ForStatement(node) => node.visit_with(visitor),
        NodeKindData::ForInStatement(node) => node.visit_with(visitor),
        NodeKindData::ForOfStatement(node) => node.visit_with(visitor),
        NodeKindData::SwitchStatement(node) => node.visit_with(visitor),
        NodeKindData::WithStatement(node) => node.visit_with(visitor),
        NodeKindData::Class(node) => node.visit_with(visitor),
        NodeKindData::ClassBody(node) => node.visit_with(visitor),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_ast::{Lang, SourceType};
    use swc_next_ecma_codegen::{Comments, Options as GeneratorOptions, generate};
    use swc_next_ecma_parser::{CommentMode, NoTokenParserConfig, Options, Parser};

    use crate::{CompressOptions, MangleOptions, Minifier, MinifierOptions, PropertyMangleOptions};

    fn minify_stable(source: &str, options: &MinifierOptions) -> String {
        let run = |input: &str| {
            let allocator = Allocator::new();
            let parsed = Parser::init(
                &allocator,
                input,
                Options {
                    source_type: SourceType::Script,
                    lang: Lang::Js,
                    preserve_parens: false,
                    comments: CommentMode::Annotations,
                    ..Options::default()
                },
                NoTokenParserConfig,
            )
            .parse();
            let mut ast = parsed.ast;
            Minifier::minify(&mut ast, options.clone());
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

    #[test]
    fn constant_record_propagation() {
        let no_mangle = MinifierOptions {
            define: None,
            compress: Some(CompressOptions::default()),
            mangle: None,
        };
        let no_reduce_vars = MinifierOptions {
            define: None,
            compress: Some(CompressOptions {
                reduce_vars: false,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let mangle_props = MinifierOptions {
            define: None,
            compress: Some(CompressOptions::default()),
            mangle: Some(MangleOptions {
                props: Some(PropertyMangleOptions {
                    regex: "^_".into(),
                    ..PropertyMangleOptions::default()
                }),
                ..MangleOptions::default()
            }),
        };

        let output = minify_stable(
            "function f(){const o={ x: 1, y: 2 };return o.y+o.x}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return 3}");

        let output = minify_stable(
            "function f(){const o={ x: 1, \"y\": 2, 0: 10, [\"a\"+\"b\"]: 5 };return o[\"x\"]+o.y+o[0]+o[\"0\"]+o.ab}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return 28}");

        let output = minify_stable(
            "function f(){const o={ x: 1, x: 2, \"1\": 3, 1: 4 };return o.x+o[1]}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return 6}");

        let output = minify_stable(
            "function f(){const o=({ x: 1, y: 2 });return (o).y+(o).x}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return 3}");

        let output = minify_stable(
            "function f(){const a=1;const o={ x: a, y: a+1 };return o.y+o.x}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return 3}");

        let output = minify_stable(
            "function f(){const o={ x: 1 };const z=o.x+1;return z+z}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return 4}");

        let output = minify_stable(
            "function f(){const o={ x: 1 };const p={ y: o.x };return p.y+p.y}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return 2}");

        let output = minify_stable(
            "function f(){const o={ x: 42 };const k={ name: \"x\" };return o[k.name]}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return 42}");

        let output = minify_stable(
            "function f(){const k=\"x\";const o={ x: 7 };return o[k]}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return 7}");

        let output = minify_stable(
            "function f(){function key(){return \"x\"}const o={ x: 7 };return o[key()]}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return 7}");

        let output = minify_stable(
            "function f(){const o={ x: 1 };if(o.x===1)return 2;return 3}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return 2}");

        let output = minify_stable(
            "function f(){const o={ x: 0 };let a=1;if(o.x)a=2;return a}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return 1}");

        let output = minify_stable(
            "function f(escape){const o={ x: 1, y: 2 };if(false)escape(o);return o.x+o.y}",
            &no_mangle,
        );
        assert_eq!(output, "function f(escape){return 3}");

        let output = minify_stable(
            "function f(escape){const flag=0;const o={ x: 1, y: 2 };if(flag)escape(o);return o.x+o.y}",
            &no_mangle,
        );
        assert_eq!(output, "function f(escape){return 3}");

        let output = minify_stable(
            "function f(){let k=\"x\";const flag=0;if(flag)k=\"y\";const o={ x: 7 };return o[k]}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return 7}");

        let output = minify_stable(
            "function f(){const o={ x: 1 };const z=o.x?2:(()=>{const inner=3;return inner})();return z+z}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return 4}");

        let output = minify_stable(
            "function f(sideEffect){const o={ x: 1, y: 2 };sideEffect();return ()=>o.x+o.y}",
            &no_mangle,
        );
        assert_eq!(output, "function f(sideEffect){return sideEffect(),()=>3}");

        let output = minify_stable(
            "function f(){const o={ x: 1 };function g(){return o.x}return [g,g]}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){function g(){return 1}return[g,g]}");

        let output = minify_stable(
            "function f(){function drop(x){}drop(g);const o={ x: 1 };function g(){return o.x}return [g,g]}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){function g(){return 1}return[g,g]}");

        let output = minify_stable(
            "function f(){const o={ s: \"hi\", n: null };return [o.s[0], o.n?.y]}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return[\"h\",null?.y]}");

        let output = minify_stable(
            "function f(){const o={ x: 1, y: 2 };return o.y+o.x}",
            &no_reduce_vars,
        );
        assert_eq!(output, "function f(){let o={x:1,y:2};return o.y+o.x}");

        let output = minify_stable(
            "function f(){const o={ _x: 1, _y: 2 };return o._y+o._x}",
            &mangle_props,
        );
        assert_eq!(output, "function f(){return 3}");
    }

    #[test]
    fn constant_record_soundness_guards() {
        let no_mangle = MinifierOptions {
            define: None,
            compress: Some(CompressOptions::default()),
            mangle: None,
        };

        // Escaping uses.
        let output = minify_stable(
            "function f(escape){const o={ x: 1, y: 2 };escape(o);return o.x+o.y}",
            &no_mangle,
        );
        assert!(output.contains("escape(o)"));

        let output = minify_stable("function f(){const o={ x: 1 };return [o.x, o]}", &no_mangle);
        assert!(output.contains("o={x:1}"));

        let output = minify_stable(
            "function f(){const o={ x: 1 };return { ...o, y: o.x }}",
            &no_mangle,
        );
        assert!(output.contains("o={x:1}"));

        let output = minify_stable(
            "function f(){const o={ x: 1 };return \"x\" in o && o.x}",
            &no_mangle,
        );
        assert!(output.contains("o={x:1}"));

        let output = minify_stable(
            "function f(log){const o={ x: 1 };for(var k in o)log(k);return o.x}",
            &no_mangle,
        );
        assert!(output.contains("o={x:1}"));

        let output = minify_stable(
            "function f(){const o={ x: 1 };const { x } = o;return x+o.x}",
            &no_mangle,
        );
        assert!(output.contains("o={x:1}"));

        // Mutated property uses.
        let output = minify_stable(
            "function f(){const o={ x: 1 };o.x=3;return o.x}",
            &no_mangle,
        );
        assert!(output.contains("o.x=3"));

        let output = minify_stable(
            "function f(){const o={ x: 1 };(o.x)=3;return o.x}",
            &no_mangle,
        );
        assert!(output.contains("o.x=3"));

        let output = minify_stable(
            "function f(){const o={ x: 1 };o.x+=2;return o.x}",
            &no_mangle,
        );
        assert!(output.contains("o.x+=2"));

        let output = minify_stable(
            "function f(){const o={ x: 1 };o.x++;return o.x}",
            &no_mangle,
        );
        assert!(output.contains("o.x++"));

        let output = minify_stable(
            "function f(){const o={ x: 1 };delete o.x;return o.x}",
            &no_mangle,
        );
        assert!(output.contains("delete o.x"));

        let output = minify_stable(
            "function f(){const o={ x: 1 };delete (o.x);return o.x}",
            &no_mangle,
        );
        assert!(output.contains("delete o.x"));

        let output = minify_stable(
            "function f(src){const o={ x: 1 };({ a: o.x } = src);return o.x}",
            &no_mangle,
        );
        assert!(output.contains("o.x"));

        let output = minify_stable(
            "function f(src){const o={ x: 1 };[o.x] = src;return o.x}",
            &no_mangle,
        );
        assert!(output.contains("o.x"));

        let output = minify_stable(
            "function f(arr){const o={ x: 1 };for(o.x of arr){}return o.x}",
            &no_mangle,
        );
        assert!(output.contains("o.x"));

        let output = minify_stable(
            "function f(obj){const o={ x: 1 };for(o.x in obj){}return o.x}",
            &no_mangle,
        );
        assert!(output.contains("o.x"));

        // Unknown, prototype, and dynamic keys.
        let output = minify_stable("function f(){const o={ x: 1 };return o.z+o.x}", &no_mangle);
        assert!(output.contains("o={x:1}"));

        let output = minify_stable(
            "function f(){const o={ x: 1 };return [o.toString(), o.x]}",
            &no_mangle,
        );
        assert!(output.contains("o.toString()"));

        let output = minify_stable(
            "function f(){const o={ x: 1 };return [o.__proto__, o.x]}",
            &no_mangle,
        );
        assert!(output.contains("o.__proto__"));

        let output = minify_stable(
            "function f(k){const o={ x: 1 };return o[k]+o.x}",
            &no_mangle,
        );
        assert!(output.contains("o={x:1}"));

        // Forbidden literal properties.
        let output = minify_stable(
            "function f(){const o={ __proto__: null, x: 1 };return o.x+o.x}",
            &no_mangle,
        );
        assert!(output.contains("__proto__:null"));

        let output = minify_stable(
            "function f(){const o={ \"__proto__\": null, x: 1 };return o.x+o.x}",
            &no_mangle,
        );
        assert!(output.contains("__proto__:null"));

        let output = minify_stable(
            "function f(){const o={ [\"__proto__\"]: 1, x: 2 };return o.x+o.x}",
            &no_mangle,
        );
        assert!(output.contains("[\"__proto__\"]:1"));

        let output = minify_stable(
            "function f(){const o={ get x(){return 1}, y: 2 };return o.x+o.y}",
            &no_mangle,
        );
        assert!(output.contains("get x()"));

        let output = minify_stable(
            "function f(){const o={ x(){return 1}, y: 2 };return o.y+o.y}",
            &no_mangle,
        );
        assert!(output.contains("o.y+o.y"));

        let output = minify_stable(
            "function f(a){const o={ ...a, x: 1 };return o.x+o.x}",
            &no_mangle,
        );
        assert!(output.contains("...a"));

        let output = minify_stable(
            "function f(k){const o={ [k]: 1, x: 2 };return o.x+o.x}",
            &no_mangle,
        );
        assert!(output.contains("[k]:1"));

        let output = minify_stable(
            "function f(sideEffect){const o={ x: 1, y: sideEffect() };return o.x+o.x}",
            &no_mangle,
        );
        assert!(output.contains("sideEffect()"));

        let output = minify_stable("function f(){const o={ x: 1n };return o.x+o.x}", &no_mangle);
        assert!(output.contains("o={x:1n}"));

        // Reassigned binding, read before declarator, optional chaining, size guard.
        let output = minify_stable(
            "function f(c){let o={ x: 1 };if(c)o={ x: 2 };return o.x+o.x}",
            &no_mangle,
        );
        assert!(output.contains("o={x:2}"));

        let output = minify_stable(
            "function f(){var r=g();var o={ x: 1 };function g(){return o.x}return r}",
            &no_mangle,
        );
        assert!(output.contains("o={x:1}"));

        let output = minify_stable(
            "function f(){const o={ x: 1, y: 2 };return o?.x+o.y}",
            &no_mangle,
        );
        assert!(output.contains("o?.x"));

        let output = minify_stable(
            "function f(){const o={ s: \"a_very_long_string_that_should_not_be_duplicated_repeatedly\" };return [o.s,o.s,o.s,o.s,o.s]}",
            &no_mangle,
        );
        assert!(
            output
                .contains("o={s:\"a_very_long_string_that_should_not_be_duplicated_repeatedly\"}")
        );
    }
}
