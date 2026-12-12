//! Multi-call trivial wrapper function inlining (`inline`) during reduction.
//!
//! Plans inlining for local functions that return a parameter or constant
//! across multiple direct calls, removing the wrapper declaration in the same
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
    ArgumentData, Ast, Expr, ExprData, FormalParameterItemData, FormalParameterPatternData,
    FormalParameters, Function, NodeId, NodeKindData, StmtData, SymbolId, VisitWith,
};
use swc_next_ecma_semantic::{
    NameResolution, ReferenceId, Semantic, SymbolFlags, scope::ScopeKind,
};

use super::{
    Constant, Context, Declarations, Reduction, References, cost,
    eval::Eval,
    unused::{Container, UNUSED_NONE, dropped_parts},
};
use crate::{
    compress::{
        effects::may_have_side_effects,
        iife,
        inline::{noinline, pure_annotation},
        value::{Value, skip_parentheses},
    },
    dynamic::DynamicScopes,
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

#[derive(Clone, Copy)]
pub(super) struct WrapperCandidate {
    pub(super) symbol: SymbolId,
    binding: NodeId,
    function: Function,
    kind: WrapperKind,
}

#[derive(Clone, Copy)]
pub(super) enum WrapperKind {
    Param(usize),
    Expr(Expr),
    Empty,
}

impl Reduction {
    /// Collects candidate trivial multi-call local wrapper functions after the
    /// initial reduction pass. Cheap body shape checks run first to skip
    /// non-trivial functions before inspecting semantic uses or walking bodies.
    pub(super) fn collect_wrapper_candidates(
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
                                self.eval::<true, false, true>(ast, context, declarations, expr),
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

    /// Inlines trivial multi-call local wrapper functions (`function id(a, b) { return b }`
    /// or constant-returning wrappers) when all live uses are direct qualifying calls,
    /// and marks the wrapper function for removal in the same pass.
    pub(super) fn inline_wrappers(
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
                        match self.eval::<true, false, true>(ast, context, declarations, expr) {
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
                    *slot = UNUSED_NONE;
                }
                let mut ready = std::mem::take(&mut self.ready);
                self.remove_references(
                    ast,
                    context,
                    declarations,
                    Container::Function(candidate.function),
                    &mut ready,
                );
                for (use_id, call, call_body) in calls {
                    self.wrapper_calls.insert(call.node_id(), call_body);
                    self.remove_reference(context, declarations, use_id, &mut ready);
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
                        self.remove_reference(context, declarations, id, &mut ready);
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
