//! Trivial wrapper function inlining (`inline`) during reduction.
//!
//! Plans inlining for local functions that return a parameter or constant
//! across its direct calls, removing the wrapper declaration in the same
//! pass.
//!
//! ```js
//! // Before
//! function f(a, b) {
//!   function id(x) {
//!     return x;
//!   }
//!   return [id(a), id(b)];
//! }
//!
//! // After
//! function f(a, b) {
//!   return [a, b];
//! }
//! ```

use swc_next_ecma_ast::{
    ArgumentData, Ast, BinaryOperator, Expr, ExprData, Function, NodeId, SymbolId, UnaryOperator,
    VisitWith,
};
use swc_next_ecma_semantic::{ReferenceId, Semantic, SymbolFlags, scope::ScopeKind};

use super::{
    Constant, Context, Declarations, Reduction, References, cost,
    eval::Eval,
    trim::record_trimmed_len,
    unused::{Container, UnusedState, dropped_parts},
};
use crate::{
    compress::{
        effects::may_run_code,
        iife,
        inline::{noinline, pure_annotation},
        parameters::ParamList,
        value::{Value, skip_parentheses},
    },
    id_set::IdSet,
};

/// Body of a trivial local wrapper function whose direct calls can be
/// inlined without cloning AST nodes.
#[derive(Clone, Copy)]
pub(in crate::compress) enum WrapperBody {
    /// Returns the argument at the given parameter index (`function id(a, b) { return b }`).
    /// When `keep_trailing` is true, trailing arguments after `index` may have side effects
    /// and must be preserved before the returned expression (which reduction proved constant).
    Param { index: usize, keep_trailing: bool },
    /// Returns a compile-time constant (`function c() { return 1 }`, `function noop() {}`).
    Constant(Constant),
}

/// How the replacement for a wrapper call uses an argument.
pub(in crate::compress) enum WrapperArgument {
    Returned,
    Effects,
    Dropped,
}

impl WrapperBody {
    /// Reduction must account for the same reads that inlining removes.
    pub(in crate::compress) fn argument(self, position: usize) -> WrapperArgument {
        match self {
            Self::Param { index, .. } if position == index => WrapperArgument::Returned,
            Self::Param {
                index,
                keep_trailing: false,
            } if position > index => WrapperArgument::Dropped,
            _ => WrapperArgument::Effects,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct WrapperCandidate {
    pub(super) symbol: SymbolId,
    binding: NodeId,
    function: Function,
    kind: WrapperKind,
    /// Whether `iife::uses_function_context` has already been verified false.
    context_checked: bool,
}

#[derive(Clone, Copy)]
pub(super) enum WrapperKind {
    Param(usize),
    Expr(Expr),
    Empty,
}

impl Reduction {
    /// Collects candidate trivial local wrapper functions after the
    /// initial reduction pass. Cheap body shape checks run first to skip
    /// non-trivial functions before inspecting semantic uses or walking bodies.
    pub(super) fn collect_wrapper_candidates(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        self.collect_wrapper_candidates_inner::<false>(ast, context, declarations, None);
    }

    /// Re-collects wrapper candidates after newly resolved returns or newly
    /// inlined omitted parameters make previously skipped wrappers eligible.
    #[cold]
    #[inline(never)]
    pub(super) fn recollect_wrapper_candidates(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let mut existing = IdSet::default();
        for candidate in &self.wrapper_candidates {
            existing.insert(candidate.symbol);
        }
        let before = self.wrapper_candidates.len();
        self.collect_wrapper_candidates_inner::<true>(ast, context, declarations, Some(&existing));
        if self.wrapper_candidates.len() != before {
            self.wrapper_callee_calls_built = false;
        }
    }

    fn collect_wrapper_candidates_inner<const CHECK_EXISTING: bool>(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        existing: Option<&IdSet<SymbolId>>,
    ) {
        if declarations.callee_calls.is_empty() || declarations.wrapper_functions.is_empty() {
            return;
        }
        let semantic = context.semantic;
        let has_comments = !ast.comments().is_empty();
        let has_dynamic = !context.dynamic.is_empty();
        for &(name, function, param_list, returned_expr) in &declarations.wrapper_functions {
            let Some(symbol) = semantic.symbol_of(name) else {
                continue;
            };
            if (CHECK_EXISTING && existing.is_some_and(|existing| existing.contains(symbol)))
                || self.removed_symbols.contains(symbol)
                || context.not_read_only.contains(symbol)
                || !context.in_function.contains(symbol)
                || !self.is_used(semantic, symbol)
            {
                continue;
            }
            let flags = semantic.symbol_flags(symbol);
            if !flags.contains(SymbolFlags::FUNCTION)
                || flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
                || (has_dynamic && context.dynamic.contains(semantic, symbol))
                || semantic.declaration_ids(symbol).len() != 1
            {
                continue;
            }
            let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
            if declaration.node != name
                || !matches!(
                    semantic.scope(declaration.scope).kind,
                    ScopeKind::Function | ScopeKind::FunctionBody
                )
            {
                continue;
            }
            let returned_value = match returned_expr {
                None => None,
                Some(expr) => {
                    let value = skip_parentheses(ast, expr);
                    match ast.expr_data(value) {
                        ExprData::IdentifierReference(_) => Some(value),
                        ExprData::BigIntLiteral(_) => continue,
                        _ if self.may_be_wrapper_expr::<false>(
                            ast,
                            context,
                            declarations,
                            value,
                        ) =>
                        {
                            Some(value)
                        }
                        _ => continue,
                    }
                }
            };
            // Without dynamic lookup, no scope is visible to it.
            let check_dynamic = if !has_dynamic {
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
            if let Some(dynamic) = check_dynamic
                && param_list
                    .items_slice(&declarations.param_symbols)
                    .iter()
                    .any(|&raw| dynamic.contains(semantic, SymbolId::from_usize(raw as usize)))
            {
                continue;
            }
            // A wrapper can only be inlined if a live use is a direct
            // non-noinline call; uses are only ever removed.
            if !self.live_uses(semantic, symbol).any(|use_id| {
                let reference = semantic.reference(use_id);
                reference.symbol == Some(symbol)
                    && declarations.callees.contains(reference.node)
                    && !declarations.noinline.contains(reference.node)
            }) {
                continue;
            }
            let (kind, context_checked) = match returned_value {
                None => (WrapperKind::Empty, true),
                Some(value) => (
                    classify_wrapper_value(
                        ast,
                        semantic,
                        param_list,
                        &declarations.param_symbols,
                        value,
                    ),
                    false,
                ),
            };
            self.wrapper_candidates.push(WrapperCandidate {
                symbol,
                binding: name,
                function,
                kind,
                context_checked,
            });
        }
    }

    /// Whether an argument that the wrapper does not use can be removed. An
    /// annotated call stays when `side_effects` is off.
    fn droppable_argument(&self, ast: &Ast<'_>, context: &Context<'_, '_>, arg: Expr) -> bool {
        if context.options.side_effects {
            self.expr_is_pure(ast, context, arg)
        } else {
            !may_run_code(ast, arg)
        }
    }

    /// Inlines trivial local wrapper functions (`function id(a, b) { return b }`
    /// or constant-returning wrappers) when all live uses are direct qualifying calls,
    /// and marks the wrapper function for removal in the same pass.
    pub(super) fn inline_wrappers(
        &mut self,
        ast: &mut Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        dropped_args: &IdSet<NodeId>,
        moves_decided: bool,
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
                let mut candidate = current[idx];
                if self.removed_symbols.contains(candidate.symbol) {
                    continue;
                }
                // A function with one use moves there when it can. A move that
                // is already decided stays.
                let live = self.live_use_count(semantic, candidate.symbol);
                let movable = live == 1 && self.moved.has_function(candidate.function.node_id());
                if live == 0 || movable && moves_decided {
                    continue;
                }
                // Check direct-callee eligibility before running constant
                // evaluation or walking the function body for context reads.
                let mut all_callees = true;
                let mut any_callee = false;
                for use_id in self.live_uses(semantic, candidate.symbol) {
                    let reference = semantic.reference(use_id);
                    let use_node = reference.node;
                    if reference.symbol == Some(candidate.symbol)
                        && declarations.callees.contains(use_node)
                        && !declarations.noinline.contains(use_node)
                    {
                        any_callee = true;
                    } else {
                        all_callees = false;
                    }
                }
                if !any_callee {
                    continue;
                }
                if !all_callees {
                    remaining.push(candidate);
                    continue;
                }
                let body = match candidate.kind {
                    WrapperKind::Param(index) => WrapperBody::Param {
                        index,
                        keep_trailing: false,
                    },
                    WrapperKind::Empty => WrapperBody::Constant(Constant::Undefined),
                    WrapperKind::Expr(expr) => {
                        match self.eval(
                            ast,
                            context,
                            declarations,
                            expr,
                            super::eval::EvalMode::new(true, false, true),
                        ) {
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
                if !candidate.context_checked {
                    if iife::uses_function_context(ast, candidate.function) {
                        continue;
                    }
                    candidate.context_checked = true;
                }
                let uses: Vec<ReferenceId> = self.live_uses(semantic, candidate.symbol).collect();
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
                    let Some(&call) = self.wrapper_callee_calls.get(&use_node) else {
                        all_ok = false;
                        break;
                    };
                    let call_node = call.node_id();
                    if context.dropped_calls.contains(call_node) {
                        all_ok = false;
                        break;
                    }
                    if call.optional(ast)
                        || call.pure(ast)
                        || has_comments && pure_annotation(ast, ast.span(call_node))
                    {
                        all_ok = false;
                        break;
                    }
                    let mut arguments = call.arguments(ast);
                    // An earlier round may have dropped trailing pure
                    // arguments of the call and removed their references
                    // while the wrapper was not accepted yet. The call
                    // keeps them dropped.
                    let kept = arguments.len()
                        - arguments
                            .iter()
                            .rev()
                            .take_while(|&id| {
                                matches!(
                                    ast.argument_data(ast.get_node_in_sub_range(id)),
                                    ArgumentData::Expr(arg) if dropped_args.contains(arg.node_id())
                                )
                            })
                            .count();
                    if kept < arguments.len() {
                        arguments.split_off(kept);
                    }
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
                                    self.droppable_argument(ast, context, arg)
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
                    calls.push((use_id, call, call_body, arguments));
                }
                // A returned argument that is not a literal, or an argument
                // with side effects, can keep a moved function in the output,
                // as in `(x => x)(load())` and `(x => x)(Infinity)`.
                let moves = movable
                    && calls.iter().all(|(_, _, call_body, arguments)| {
                        arguments.iter().enumerate().all(|(position, id)| {
                            let ArgumentData::Expr(arg) =
                                ast.argument_data(ast.get_node_in_sub_range(id))
                            else {
                                return false;
                            };
                            match call_body.argument(position) {
                                WrapperArgument::Returned => iife::is_constant(ast, arg),
                                _ => self.droppable_argument(ast, context, arg),
                            }
                        })
                    });
                if !all_ok || moves {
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
                for (use_id, call, call_body, arguments) in calls {
                    self.wrapper_calls.insert(call.node_id(), call_body);
                    if arguments.len() < call.arguments(ast).len() {
                        record_trimmed_len(
                            &mut self.wrapper_trimmed_args,
                            call.node_id(),
                            arguments.len(),
                        );
                    }
                    self.remove_reference(context, use_id, &mut ready);
                    let mut finder = References {
                        ast,
                        semantic,
                        found: Vec::new(),
                    };
                    let mut reads = Vec::new();
                    let pure = |node| self.pure_local_read(ast, context, node);
                    for (position, id) in arguments.iter().enumerate() {
                        let ArgumentData::Expr(arg) =
                            ast.argument_data(ast.get_node_in_sub_range(id))
                        else {
                            continue;
                        };
                        match call_body.argument(position) {
                            WrapperArgument::Returned => {}
                            WrapperArgument::Dropped => arg.visit_with(&mut finder),
                            WrapperArgument::Effects => {
                                if context.options.side_effects {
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
    /// Cheap pre-filter for whether a non-parameter returned expression can
    /// evaluate to a constant or pending value in `inline_wrappers`.
    ///
    /// Inside `CallExpression` arguments (`IN_CALL = true`), `eval` delegates
    /// to `call_may_become_constant` / `may_become_constant_init`, where
    /// omitted parameters of moved functions may later be inlined into
    /// `self.inlined_set` by `parameters::trailing_parameters`.
    fn may_be_wrapper_expr<const IN_CALL: bool>(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
    ) -> bool {
        let options = context.options;
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => self
                .may_be_wrapper_expr::<IN_CALL>(
                    ast,
                    context,
                    declarations,
                    parenthesized.expression(ast),
                ),
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_) => true,
            ExprData::IdentifierReference(_) => {
                let node = expr.node_id();
                self.inlined_set.contains(node)
                    || context.globals_filter.contains(node)
                    || self.may_inline_identifier(context, node, false, true)
                    || (IN_CALL
                        && context.semantic.reference_of(node).is_some_and(|id| {
                            context.semantic.reference(id).symbol.is_some_and(|symbol| {
                                context
                                    .semantic
                                    .symbol_flags(symbol)
                                    .contains(SymbolFlags::PARAMETER)
                            })
                        }))
            }
            ExprData::MemberExpression(member) => {
                let node = expr.node_id();
                (self.has_inlined_members && self.inlined_set.contains(node))
                    || self.global_members.contains(node)
                    || self.has_record_candidates
                        && !member.optional(ast)
                        && self.may_inline_record_member(ast, member)
            }
            ExprData::UnaryExpression(unary) => {
                unary.operator(ast) != UnaryOperator::Delete
                    && self.may_be_wrapper_expr::<IN_CALL>(
                        ast,
                        context,
                        declarations,
                        unary.argument(ast),
                    )
            }
            ExprData::BinaryExpression(binary) => {
                !matches!(
                    binary.operator(ast),
                    BinaryOperator::In | BinaryOperator::Instanceof
                ) && self.may_be_wrapper_expr::<IN_CALL>(
                    ast,
                    context,
                    declarations,
                    binary.left(ast),
                ) && self.may_be_wrapper_expr::<IN_CALL>(
                    ast,
                    context,
                    declarations,
                    binary.right(ast),
                )
            }
            ExprData::LogicalExpression(logical) => {
                options.dead_code
                    && self.may_be_wrapper_expr::<IN_CALL>(
                        ast,
                        context,
                        declarations,
                        logical.left(ast),
                    )
            }
            ExprData::ConditionalExpression(conditional) => {
                options.dead_code
                    && self.may_be_wrapper_expr::<IN_CALL>(
                        ast,
                        context,
                        declarations,
                        conditional.test(ast),
                    )
            }
            ExprData::CallExpression(call) => {
                context.dropped_calls.contains(expr.node_id())
                    || options.inline
                        && self
                            .classify_potential_constant_call(ast, context, declarations, call)
                            .is_some()
                        && call.arguments(ast).iter().all(|id| {
                            let ArgumentData::Expr(arg) =
                                ast.argument_data(ast.get_node_in_sub_range(id))
                            else {
                                return false;
                            };
                            self.may_be_wrapper_expr::<true>(ast, context, declarations, arg)
                        })
            }
            ExprData::ChainExpression(_) => context.dropped_calls.contains(expr.node_id()),
            ExprData::TemplateLiteral(template) => {
                template.expressions(ast).is_empty()
                    || options.evaluate
                        && template.expressions(ast).iter().all(|id| {
                            self.may_be_wrapper_expr::<IN_CALL>(
                                ast,
                                context,
                                declarations,
                                ast.get_node_in_sub_range(id),
                            )
                        })
            }
            ExprData::SequenceExpression(sequence) => {
                options.side_effects
                    && sequence
                        .expressions(ast)
                        .iter()
                        .next_back()
                        .is_some_and(|id| {
                            self.may_be_wrapper_expr::<IN_CALL>(
                                ast,
                                context,
                                declarations,
                                ast.get_node_in_sub_range(id),
                            )
                        })
            }
            _ => false,
        }
    }
}

/// Classifies a single-return function's returned expression using its cached
/// `ParamList` without walking parameter AST nodes.
fn classify_wrapper_value(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    list: ParamList,
    symbols: &[u32],
    value: Expr,
) -> WrapperKind {
    if matches!(ast.expr_data(value), ExprData::IdentifierReference(_))
        && let Some(ref_id) = semantic.reference_of(value.node_id())
        && let Some(symbol) = semantic.reference(ref_id).symbol
        && let Some(index) = list.position_of(symbols, symbol)
    {
        let mut decls = semantic.declarations(symbol);
        if decls.next().is_some() && decls.next().is_none() {
            return WrapperKind::Param(index);
        }
    }
    WrapperKind::Expr(value)
}
