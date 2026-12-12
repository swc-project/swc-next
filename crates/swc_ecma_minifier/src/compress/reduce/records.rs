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

use std::cmp::Reverse;

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Ast, ExprData, IdentifierReference, MemberExpression, NodeId, NodeKind, NodeKindData,
    ObjectExpression, ObjectProperty, ObjectPropertyKindData, PropertyKeyData, PropertyKind,
    ScopeId, SimpleAssignmentTarget, SimpleAssignmentTargetData, SymbolId, UnaryExpression,
    UnaryOperator, VariableDeclarator, Visit, VisitWith,
};
use swc_next_ecma_semantic::{Declaration, NameResolution, ReferenceId, Semantic, SymbolFlags};

use super::{
    Constant, Context, Declarations, Declarator, Reduction, References, cost,
    eval::{ConstInit, Eval},
    reads_follow,
    unused::{Container, UNUSED_NONE},
};
use crate::compress::{
    annotations::{PURE_ANNOTATIONS, annotated_before, has_annotation},
    fold::value_to_property_key,
    order::Extent,
    value::{Value, skip_parentheses},
};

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
}

enum KeyEval {
    Static(Vec<u8>),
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
    props: FxHashMap<Vec<u8>, Value<'a>>,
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
            if has_annotation(ast, removed) || annotated_before(ast, start, &PURE_ANNOTATIONS) {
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
            if self.classify_const_init(ast, context, declarations, property.value(ast))
                == ConstInit::Never
            {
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
            self.classify_const_init(ast, context, declarations, expr) != ConstInit::Never
        } else {
            false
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
        let mut added_from = 0usize;
        loop {
            for candidate in &self.record_candidates[added_from..] {
                let symbol = candidate.symbol;
                for &use_id in semantic.uses(symbol) {
                    let reference = semantic.reference(use_id);
                    if reference.resolution() == NameResolution::Resolved(symbol)
                        && ast.node_kind(reference.node) == NodeKind::IdentifierReference
                    {
                        self.record_candidate_reads.insert(reference.node);
                    }
                }
            }
            added_from = self.record_candidates.len();
            for entry in semantic.iter_symbols() {
                let symbol = entry.id;
                if self.inline_candidate_symbols.contains(symbol)
                    || self.record_candidate_symbols.contains(symbol)
                    || self
                        .dormant_written
                        .as_ref()
                        .is_some_and(|dormant| dormant.symbols.contains(symbol))
                    || self
                        .deferred_param
                        .as_ref()
                        .is_some_and(|deferred| deferred.symbols.contains(symbol))
                {
                    continue;
                }
                let flags = entry.symbol.flags;
                if !flags.intersects(
                    SymbolFlags::FUNCTION_SCOPED_VAR
                        | SymbolFlags::BLOCK_SCOPED_VAR
                        | SymbolFlags::CONST_VAR,
                ) || flags.intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
                    || !context.in_function.contains(symbol)
                    || semantic.uses(symbol).is_empty()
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
                self.try_push_inline_candidate(
                    ast,
                    context,
                    declarations,
                    symbol,
                    entry.symbol.name,
                    declaration,
                    declarator,
                );
            }
            if self.record_candidates.len() == added_from {
                break;
            }
        }
        self.record_candidates
            .sort_unstable_by_key(|candidate| candidate.extent.start);
    }

    fn drop_record_candidate(&mut self, semantic: &Semantic<'_>, symbol: SymbolId) {
        self.record_candidate_symbols.remove(symbol);
        for &use_id in semantic.uses(symbol) {
            let reference = semantic.reference(use_id);
            if reference.resolution() == NameResolution::Resolved(symbol) {
                self.record_candidate_reads.remove(reference.node);
            }
        }
    }

    /// Propagates constant property reads from non-escaping local constant
    /// records and removes their declarations. Returns whether any record was
    /// propagated.
    pub(super) fn inline_records(
        &mut self,
        ast: &mut Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) -> bool {
        if self.record_candidates.is_empty() {
            return false;
        }
        let semantic = context.semantic;
        let can_remove_more = context.options.dead_code && !self.pending_branches.is_empty();
        let candidates = std::mem::take(&mut self.record_candidates);
        let mut next_candidates = Vec::new();
        let mut ready_records: Vec<ReadyRecord<'_>> = Vec::new();

        for candidate in candidates {
            let RecordCandidate {
                holder,
                extent,
                symbol,
                scope,
                object,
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
            let live: Vec<ReferenceId> = if self.removed_count == 0 {
                semantic.uses(symbol).to_vec()
            } else {
                self.live_uses(semantic, symbol).collect()
            };
            if live.is_empty() {
                self.drop_record_candidate(semantic, symbol);
                continue;
            }
            let refs_ok = live.iter().all(|&id| {
                let reference = semantic.reference(id);
                reference.resolution() == NameResolution::Resolved(symbol)
                    && reference.flags.is_read_only()
                    && !declarations.deleted.contains(reference.node)
                    && ast.node_kind(reference.node) == NodeKind::IdentifierReference
            });
            if !refs_ok {
                if can_remove_more {
                    next_candidates.push(candidate);
                } else {
                    self.drop_record_candidate(semantic, symbol);
                }
                continue;
            }
            if !reads_follow(
                ast,
                context,
                &self.moved,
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
                        if bytes.as_slice() == b"__proto__" {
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
                match self.eval::<true, true, false>(
                    ast,
                    context,
                    declarations,
                    property.value(ast),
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

        // Targeted lazy walk over only the surviving candidates' declaration scopes.
        let mut target_refs = FxHashMap::default();
        let mut scopes: Vec<(Extent, NodeId)> = Vec::with_capacity(ready_records.len());
        for (idx, record) in ready_records.iter().enumerate() {
            for &id in &record.live {
                target_refs.insert(semantic.reference(id).node, idx);
            }
            let scope_node = semantic.scope(record.candidate.scope).node;
            scopes.push((context.order.extent(scope_node), scope_node));
        }
        scopes.sort_unstable_by_key(|&(extent, _)| (extent.start, Reverse(extent.end)));

        let mut visitor = RecordUseVisitor {
            ast,
            target_refs: &target_refs,
            rejected: vec![false; ready_records.len()],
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
            let candidate = record.candidate;
            if rejected[idx] || all_reads[idx].len() != record.live.len() {
                if can_remove_more {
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
            for &member in &all_reads[idx] {
                let key = match self.evaluate_member_key(ast, context, declarations, member) {
                    KeyEval::Static(bytes) => {
                        if bytes.as_slice() == b"__proto__" {
                            read_state = PropEval::Never;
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
                        break;
                    }
                };
                let Some(&val) = record.props.get(key.as_slice()) else {
                    read_state = PropEval::Never;
                    break;
                };
                let Some(val_cost) = cost(val, context.options.booleans) else {
                    read_state = PropEval::Never;
                    break;
                };
                total_read_cost = total_read_cost.saturating_add(name_len + 1 + key.len());
                total_inlined_cost = total_inlined_cost.saturating_add(val_cost);
                resolved.push((member, val));
            }
            match read_state {
                PropEval::Pending => {
                    next_candidates.push(candidate);
                    continue;
                }
                PropEval::Never => {
                    if can_remove_more {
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
                *state = UNUSED_NONE;
            }
            self.has_inlined_members = true;
            changed = true;

            let mut ready = std::mem::take(&mut self.ready);
            for (member, val) in resolved {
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
                self.inlined_set.insert(node);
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
                        self.remove_reference(context, declarations, id, &mut ready);
                    }
                }
            }
            for id in record.live {
                self.remove_reference(context, declarations, id, &mut ready);
            }
            self.remove_references(
                ast,
                context,
                declarations,
                Container::Declarator(candidate.declarator),
                &mut ready,
            );
            self.ready = ready;
        }

        self.has_record_candidates = !next_candidates.is_empty();
        self.record_candidates = next_candidates;
        changed
    }

    fn evaluate_object_key(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        property: ObjectProperty,
    ) -> KeyEval {
        let key = property.key(ast);
        if !property.computed(ast) {
            match ast.property_key_data(key) {
                PropertyKeyData::IdentifierName(name) => {
                    KeyEval::Static(ast.get_utf8(name.name(ast)).as_bytes().to_vec())
                }
                PropertyKeyData::Expr(expr) => match ast.expr_data(expr) {
                    ExprData::StringLiteral(literal) => {
                        KeyEval::Static(ast.get_wtf8(literal.value(ast)).as_bytes().to_vec())
                    }
                    ExprData::NumericLiteral(literal) => {
                        match value_to_property_key(Value::Number(literal.value(ast))) {
                            Some(static_key) => KeyEval::Static(static_key.as_bytes().to_vec()),
                            None => KeyEval::Never,
                        }
                    }
                    _ => KeyEval::Never,
                },
            }
        } else if let PropertyKeyData::Expr(expr) = ast.property_key_data(key) {
            match self.eval::<true, true, false>(ast, context, declarations, expr) {
                Eval::Constant(value) => match value_to_property_key(value) {
                    Some(static_key) => KeyEval::Static(static_key.as_bytes().to_vec()),
                    None => KeyEval::Never,
                },
                Eval::Pending => KeyEval::Pending,
                Eval::Never => KeyEval::Never,
            }
        } else {
            KeyEval::Never
        }
    }

    fn evaluate_member_key(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        member: MemberExpression,
    ) -> KeyEval {
        match ast.property_key_data(member.property(ast)) {
            PropertyKeyData::IdentifierName(name) if !member.computed(ast) => {
                KeyEval::Static(ast.get_utf8(name.name(ast)).as_bytes().to_vec())
            }
            PropertyKeyData::Expr(expr) if member.computed(ast) => {
                match self.eval::<true, true, false>(ast, context, declarations, expr) {
                    Eval::Constant(value) => match value_to_property_key(value) {
                        Some(static_key) => KeyEval::Static(static_key.as_bytes().to_vec()),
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

/// Visits a candidate's declaration scope to verify that every live use of a
/// record binding appears exclusively as the unwrapped object of a read-only,
/// non-optional `MemberExpression`.
struct RecordUseVisitor<'a, 'b> {
    ast: &'b Ast<'a>,
    target_refs: &'b FxHashMap<NodeId, usize>,
    rejected: Vec<bool>,
    reads: Vec<Vec<MemberExpression>>,
}

impl<'a> Visit<'a> for RecordUseVisitor<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn visit_member_expression(&mut self, member: MemberExpression) {
        if !member.optional(self.ast) {
            let object = skip_parentheses(self.ast, member.object(self.ast));
            if let ExprData::IdentifierReference(_) = self.ast.expr_data(object)
                && let Some(&idx) = self.target_refs.get(&object.node_id())
            {
                if !self.rejected[idx] {
                    self.reads[idx].push(member);
                }
                if member.computed(self.ast) {
                    member.property(self.ast).visit_with(self);
                }
                return;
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
        if let Some(&idx) = self.target_refs.get(&node.node_id()) {
            self.rejected[idx] = true;
        }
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
    use swc_next_ecma_codegen::{Options as GeneratorOptions, generate};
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
    fn constant_record_propagation() {
        let no_mangle = MinifierOptions {
            compress: Some(CompressOptions::default()),
            mangle: None,
        };
        let no_reduce_vars = MinifierOptions {
            compress: Some(CompressOptions {
                reduce_vars: false,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let mangle_props = MinifierOptions {
            compress: Some(CompressOptions::default()),
            mangle: Some(MangleOptions {
                props: Some(PropertyMangleOptions::default()),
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
