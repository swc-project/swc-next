//! Constant expression and single-return call evaluation during reduction.
//!
//! Evaluates expressions over known local constants and folds calls to
//! single-return functions whose arguments are all constant.
//!
//! ```js
//! // Before
//! function f() {
//!   function add(a, b) {
//!     return a + b;
//!   }
//!   return add(1, 2);
//! }
//!
//! // After
//! function f() {
//!   return 3;
//! }
//! ```

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    ArgumentData, Ast, BinaryOperator, CallExpression, Expr, ExprData, FormalParameterItemData,
    FormalParameterPatternData, FormalParameters, Function, LogicalOperator, MemberExpression,
    NodeId, NodeKindData, SymbolId, UnaryOperator,
};
use swc_next_ecma_semantic::{NameResolution, SymbolFlags, scope::ScopeKind};

use super::{
    Context, Declarations, Reduction,
    declarations::{DECL_TAG_FUNCTION, DECL_TAG_MASK},
};
use crate::{
    compress::{
        effects::may_have_side_effects,
        iife,
        inline::noinline,
        quoted_length, substitution_length,
        value::{Value, skip_parentheses},
    },
    id_set::IdSet,
};

/// Lazily built index of `CallExpression` nodes that may fold to constants
/// (`call_constant` / `call_may_become_constant`) and the eligible local
/// function declarations they invoke.
pub(super) struct ConstantCalls {
    /// Non-optional `CallExpression` nodes whose callee is an eligible local
    /// function declaration, a movable non-function binding, or an inlinable
    /// IIFE.
    calls: IdSet<NodeId>,
    /// Symbols of local function declarations that passed cheap shape checks
    /// (and have not been rejected by `uses_function_context`).
    inlinable_symbols: IdSet<SymbolId>,
    /// Lazily verified `(params, returned_expr)` for symbols in
    /// `inlinable_symbols` that have passed `uses_function_context`.
    inlinable_functions: FxHashMap<SymbolId, (FormalParameters, Expr)>,
    /// Number of `Reduction::record_candidates` already synced into `calls`
    /// and `inlinable_symbols` while `has_record_candidates` is true.
    records_synced: usize,
}

#[derive(Default)]
pub(super) enum ConstantCallsState {
    #[default]
    Uninit,
    Empty {
        records_synced: usize,
    },
    Some(Box<ConstantCalls>),
}

/// Result of single-pass constant evaluation.
pub(super) enum Eval<'a> {
    /// The expression evaluates to a constant now.
    Constant(Value<'a>),
    /// The expression is not constant yet, but may become constant when more
    /// bindings are inlined.
    Pending,
    /// The expression is not constant and can never become constant.
    Never,
}

impl Reduction {
    /// Returns whether `call` is a non-optional call whose callee is an
    /// eligible local function declaration, a movable non-function binding, or
    /// an inlinable IIFE.
    #[inline]
    fn is_potential_constant_call(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        call: NodeId,
    ) -> bool {
        let state = self.constant_calls.borrow();
        let needs_sync = self.has_record_candidates;
        match &*state {
            ConstantCallsState::Some(cc)
                if !needs_sync || self.record_candidates.len() <= cc.records_synced =>
            {
                return cc.calls.contains(call);
            }
            ConstantCallsState::Empty { records_synced }
                if !needs_sync || self.record_candidates.len() <= *records_synced =>
            {
                return false;
            }
            _ => {}
        }
        drop(state);
        self.is_potential_constant_call_slow(ast, context, declarations, call)
    }

    #[cold]
    #[inline(never)]
    fn is_potential_constant_call_slow(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        call: NodeId,
    ) -> bool {
        self.ensure_constant_calls(ast, context, declarations);
        match &*self.constant_calls.borrow() {
            ConstantCallsState::Some(cc) => cc.calls.contains(call),
            _ => false,
        }
    }

    #[cold]
    #[inline(never)]
    fn ensure_constant_calls(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let is_uninit = matches!(&*self.constant_calls.borrow(), ConstantCallsState::Uninit);
        if is_uninit {
            let built = self.build_constant_calls(ast, context, declarations);
            *self.constant_calls.borrow_mut() = built;
        } else {
            self.sync_constant_calls_records(ast, context, declarations);
        }
    }

    #[cold]
    #[inline(never)]
    fn build_constant_calls(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) -> ConstantCallsState {
        let semantic = context.semantic;
        let records_synced = if self.has_record_candidates {
            self.record_candidates.len()
        } else {
            0
        };
        let mut inlinable_symbols = IdSet::default();
        let mut candidate_callees = IdSet::default();
        let mut has_callees = false;

        // `wrapper_functions` already pre-filtered `FunctionDeclaration`s during
        // `Declarations::scan` to non-async, non-generator, simple-param,
        // directive-free empty or single-return functions.
        for &(binding, _, _, returned_value) in &declarations.wrapper_functions {
            let Some(value) = returned_value else {
                continue;
            };
            if !self.may_become_constant_body(ast, context, value) {
                continue;
            }
            let Some(symbol) = semantic.symbol_of(binding) else {
                continue;
            };
            if !context.in_function.contains(symbol) || context.not_read_only.contains(symbol) {
                continue;
            }
            let flags = semantic.symbol(symbol).flags;
            if !flags.contains(SymbolFlags::FUNCTION)
                || flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
                || context.dynamic.contains(semantic, symbol)
            {
                continue;
            }
            let uses = semantic.uses(symbol);
            if uses.is_empty() {
                continue;
            }
            let mut decls = semantic.declarations(symbol);
            let (Some(declaration), None) = (decls.next(), decls.next()) else {
                continue;
            };
            if declaration.node != binding
                || !matches!(
                    semantic.scope(declaration.scope).kind,
                    ScopeKind::Function | ScopeKind::FunctionBody
                )
            {
                continue;
            }
            inlinable_symbols.insert(symbol);
            for &use_id in uses {
                let reference = semantic.reference(use_id);
                if declarations.callees.contains(reference.node)
                    && reference.resolution() == NameResolution::Resolved(symbol)
                {
                    if !has_callees && ast.node_count() >= 512 {
                        candidate_callees = IdSet::with_capacity(ast.node_count());
                    }
                    candidate_callees.insert(reference.node);
                    has_callees = true;
                }
            }
        }

        if self.moved.has_may_move() {
            declarations.for_each_function_like_symbol(|symbol, raw| {
                if raw & DECL_TAG_MASK != DECL_TAG_FUNCTION
                    && self.moved.may_move(symbol)
                    && !semantic
                        .symbol(symbol)
                        .flags
                        .contains(SymbolFlags::FUNCTION)
                {
                    for &use_id in semantic.uses(symbol) {
                        let reference = semantic.reference(use_id);
                        if declarations.callees.contains(reference.node)
                            && reference.resolution() == NameResolution::Resolved(symbol)
                        {
                            if !has_callees && ast.node_count() >= 512 {
                                candidate_callees = IdSet::with_capacity(ast.node_count());
                            }
                            candidate_callees.insert(reference.node);
                            has_callees = true;
                        }
                    }
                }
            });
        }

        let mut calls = if has_callees && ast.node_count() >= 512 {
            IdSet::with_capacity(ast.node_count())
        } else {
            IdSet::default()
        };
        if has_callees {
            for cc in &declarations.callee_calls {
                if !cc.is_optional() && candidate_callees.contains(cc.callee) {
                    calls.insert(cc.call.node_id());
                }
            }
        }

        for iife in &declarations.iife_calls {
            let call = iife.call;
            if !call.optional(ast) {
                let callee = skip_parentheses(ast, call.callee(ast));
                if iife::inlinable(ast, callee).is_some() {
                    calls.insert(call.node_id());
                }
            }
        }

        if calls.is_known_empty() && inlinable_symbols.is_known_empty() {
            ConstantCallsState::Empty { records_synced }
        } else {
            ConstantCallsState::Some(Box::new(ConstantCalls {
                calls,
                inlinable_symbols,
                inlinable_functions: FxHashMap::default(),
                records_synced,
            }))
        }
    }

    /// Incrementally checks local function declarations that read newly
    /// registered `record_candidates`, so single-return functions reading a
    /// record property (`return obj.x`) are added once `has_record_candidates`
    /// becomes true.
    #[cold]
    #[inline(never)]
    fn sync_constant_calls_records(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let mut state = self.constant_calls.borrow_mut();
        let prev_synced = match &*state {
            ConstantCallsState::Uninit => return,
            ConstantCallsState::Empty { records_synced } => *records_synced,
            ConstantCallsState::Some(cc) => cc.records_synced,
        };
        let target_len = self.record_candidates.len();
        if target_len <= prev_synced {
            return;
        }
        let semantic = context.semantic;
        let mut newly_inlinable: Vec<SymbolId> = Vec::new();
        let mut seen_fns = IdSet::default();
        for symbol in self.record_candidate_symbols.iter() {
            for &use_id in semantic.uses(symbol) {
                let reference = semantic.reference(use_id);
                if !self.record_candidate_reads.contains(reference.node) {
                    continue;
                }
                let mut scope_id = reference.scope;
                loop {
                    let scope = semantic.scope(scope_id);
                    if scope.kind == ScopeKind::Function {
                        if let NodeKindData::Function(function) = ast.kind_data(scope.node)
                            && let Some(id) = function.id(ast)
                            && let Some(fn_symbol) = semantic.symbol_of(id.node_id())
                            && seen_fns.insert(fn_symbol)
                        {
                            let already_present = match &*state {
                                ConstantCallsState::Some(cc) => {
                                    cc.inlinable_symbols.contains(fn_symbol)
                                }
                                _ => false,
                            };
                            if !already_present
                                && !context.not_read_only.contains(fn_symbol)
                                && self
                                    .check_inlinable_function_shape(
                                        ast,
                                        context,
                                        declarations,
                                        fn_symbol,
                                    )
                                    .is_some()
                            {
                                newly_inlinable.push(fn_symbol);
                            }
                        }
                        break;
                    }
                    let Some(parent) = scope.parent else {
                        break;
                    };
                    scope_id = parent;
                }
            }
        }
        if newly_inlinable.is_empty() {
            match &mut *state {
                ConstantCallsState::Empty { records_synced } => *records_synced = target_len,
                ConstantCallsState::Some(cc) => cc.records_synced = target_len,
                ConstantCallsState::Uninit => {}
            }
            return;
        }
        let mut candidate_callees = IdSet::default();
        let mut has_callees = false;
        if matches!(&*state, ConstantCallsState::Empty { .. }) {
            *state = ConstantCallsState::Some(Box::new(ConstantCalls {
                calls: IdSet::default(),
                inlinable_symbols: IdSet::default(),
                inlinable_functions: FxHashMap::default(),
                records_synced: target_len,
            }));
        }
        if let ConstantCallsState::Some(cc) = &mut *state {
            cc.records_synced = target_len;
            for fn_symbol in newly_inlinable {
                cc.inlinable_symbols.insert(fn_symbol);
                for &use_id in semantic.uses(fn_symbol) {
                    let reference = semantic.reference(use_id);
                    if declarations.callees.contains(reference.node)
                        && reference.resolution() == NameResolution::Resolved(fn_symbol)
                    {
                        candidate_callees.insert(reference.node);
                        has_callees = true;
                    }
                }
            }
            if has_callees {
                for call_entry in &declarations.callee_calls {
                    if !call_entry.is_optional() && candidate_callees.contains(call_entry.callee) {
                        cc.calls.insert(call_entry.call.node_id());
                    }
                }
            }
        }
    }

    /// Lazily checks the cheap shape preconditions for `symbol` being an
    /// inlinable local function declaration, without walking its body or uses.
    pub(super) fn may_be_inlinable_function(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
    ) -> bool {
        let state = self.constant_calls.borrow();
        let needs_sync = self.has_record_candidates;
        match &*state {
            ConstantCallsState::Uninit => {
                drop(state);
                !context.not_read_only.contains(symbol)
                    && self
                        .check_inlinable_function_shape(ast, context, declarations, symbol)
                        .is_some()
            }
            ConstantCallsState::Empty { records_synced }
                if !needs_sync || self.record_candidates.len() <= *records_synced =>
            {
                false
            }
            ConstantCallsState::Some(cc)
                if !needs_sync || self.record_candidates.len() <= cc.records_synced =>
            {
                cc.inlinable_symbols.contains(symbol)
            }
            _ => {
                drop(state);
                self.sync_constant_calls_records(ast, context, declarations);
                match &*self.constant_calls.borrow() {
                    ConstantCallsState::Some(cc) => cc.inlinable_symbols.contains(symbol),
                    _ => false,
                }
            }
        }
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
        let mut state = self.constant_calls.borrow_mut();
        let ConstantCallsState::Some(cc) = &mut *state else {
            return None;
        };
        if !cc.inlinable_symbols.contains(symbol) {
            return None;
        }
        if let Some(&cached) = cc.inlinable_functions.get(&symbol) {
            return Some(cached);
        }
        let declaration = context
            .semantic
            .declaration(context.semantic.symbol(symbol).declaration);
        let result = declarations
            .function(symbol, declaration.node)
            .and_then(|function| {
                if context.not_read_only.contains(symbol)
                    || iife::uses_function_context(ast, function)
                {
                    return None;
                }
                let value = iife::returned_value(ast, function.body(ast))?;
                Some((function.params(ast), value))
            });
        match result {
            Some(entry) => {
                cc.inlinable_functions.insert(symbol, entry);
            }
            None => {
                cc.inlinable_symbols.remove(symbol);
            }
        }
        result
    }

    /// Evaluates the body of an eligible call given its already-evaluated
    /// constant arguments. Returns `None` if the parameter list is unsupported
    /// (rest/default/destructuring), or `Some(constant_result)` otherwise.
    #[expect(clippy::too_many_arguments)]
    fn eval_call_body<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        params: FormalParameters,
        value: Expr,
        arg_values: &[Value<'a>],
        outer: Option<&FxHashMap<SymbolId, Value<'a>>>,
        depth: u8,
    ) -> Option<Option<Value<'a>>> {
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
        Some(self.constant_with(ast, context, declarations, value, nested, depth + 1))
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
        if depth >= MAX_CALL_CONSTANT_DEPTH
            || !self.is_potential_constant_call(ast, context, declarations, call.node_id())
        {
            return None;
        }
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
        let callee = skip_parentheses(ast, call.callee(ast));
        let is_ident = match ast.expr_data(callee) {
            ExprData::IdentifierReference(_) => true,
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => false,
            _ => return None,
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
        self.eval_call_body(
            ast,
            context,
            declarations,
            params,
            value,
            arg_values,
            outer,
            depth,
        )
        .flatten()
    }

    /// Single-pass evaluation of a `CallExpression` that is already known to be
    /// in `ConstantCalls::calls` during `eval::<true, ...>`.
    fn eval_call<'a, const ALLOW_IIFE_PARAMS: bool, const INCLUDE_DORMANT: bool>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        call: CallExpression,
    ) -> Eval<'a> {
        let arguments = call.arguments(ast);
        let arg_len = arguments.len();
        let mut small_args = [Value::Undefined; 4];
        let mut large_args = Vec::new();
        let mut saw_pending = false;
        for (index, id) in arguments.iter().enumerate() {
            let ArgumentData::Expr(argument) = ast.argument_data(ast.get_node_in_sub_range(id))
            else {
                return Eval::Never;
            };
            match self.eval::<true, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                ast,
                context,
                declarations,
                argument,
            ) {
                Eval::Constant(val) => {
                    if !saw_pending {
                        if arg_len <= 4 {
                            small_args[index] = val;
                        } else {
                            large_args.push(val);
                        }
                    }
                }
                Eval::Pending => {
                    saw_pending = true;
                }
                Eval::Never => return Eval::Never,
            }
        }
        let callee = skip_parentheses(ast, call.callee(ast));
        let is_ident = match ast.expr_data(callee) {
            ExprData::IdentifierReference(_) => true,
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => false,
            _ => return Eval::Never,
        };
        if saw_pending {
            let eligible = if is_ident {
                let semantic = context.semantic;
                let Some(use_id) = semantic.reference_of(callee.node_id()) else {
                    return Eval::Never;
                };
                let NameResolution::Resolved(symbol) = semantic.reference(use_id).resolution()
                else {
                    return Eval::Never;
                };
                self.may_be_inlinable_function(ast, context, declarations, symbol)
                    || (self.moved.has_may_move()
                        && !semantic
                            .symbol(symbol)
                            .flags
                            .contains(SymbolFlags::FUNCTION)
                        && self.moved.may_move(symbol))
            } else {
                true
            };
            return if eligible { Eval::Pending } else { Eval::Never };
        }
        let arg_values: &[Value<'a>] = if arg_len <= 4 {
            &small_args[..arg_len]
        } else {
            &large_args
        };
        let (params, value) = if is_ident {
            let semantic = context.semantic;
            let Some(use_id) = semantic.reference_of(callee.node_id()) else {
                return Eval::Never;
            };
            let NameResolution::Resolved(symbol) = semantic.reference(use_id).resolution() else {
                return Eval::Never;
            };
            if let Some(inlinable) = self.inlinable_function(ast, context, declarations, symbol) {
                inlinable
            } else if self.moved.has_may_move()
                && !semantic
                    .symbol(symbol)
                    .flags
                    .contains(SymbolFlags::FUNCTION)
                && self.moved.may_move(symbol)
            {
                if let Some(func) = self.moved.candidate_function(use_id) {
                    let Some(inlinable) = iife::inlinable(ast, func) else {
                        return Eval::Never;
                    };
                    inlinable
                } else {
                    return Eval::Pending;
                }
            } else {
                return Eval::Never;
            }
        } else {
            let Some(inlinable) = iife::inlinable(ast, callee) else {
                return Eval::Never;
            };
            inlinable
        };
        if !ast.comments().is_empty() && noinline(ast, ast.span(call.node_id())) {
            return Eval::Never;
        }
        match self.eval_call_body(
            ast,
            context,
            declarations,
            params,
            value,
            arg_values,
            None,
            0,
        ) {
            Some(Some(val)) => Eval::Constant(val),
            Some(None) => Eval::Pending,
            None => Eval::Never,
        }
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
        if !self.is_potential_constant_call(ast, context, declarations, call.node_id()) {
            return false;
        }
        call.arguments(ast).iter().all(|id| {
            let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(id)) else {
                return false;
            };
            self.may_become_constant_init(ast, context, declarations, arg)
        })
    }

    /// Whether `expr` can ever evaluate to a constant in `Reduction::constant`,
    /// including calls to local inlinable functions or candidate moved functions.
    pub(super) fn may_become_constant_init(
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
            ExprData::MemberExpression(member) => {
                context.globals_filter.contains(expr.node_id())
                    || self.has_record_candidates
                        && !member.optional(ast)
                        && self.may_inline_record_member(ast, member)
            }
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
    pub(super) fn may_inline_record_member(&self, ast: &Ast<'_>, member: MemberExpression) -> bool {
        let object = skip_parentheses(ast, member.object(ast));
        matches!(ast.expr_data(object), ExprData::IdentifierReference(_))
            && self.record_candidate_reads.contains(object.node_id())
    }

    #[inline]
    pub(super) fn may_inline_identifier<
        const ALLOW_IIFE_PARAMS: bool,
        const INCLUDE_DORMANT: bool,
    >(
        &self,
        context: &Context<'_, '_>,
        node: NodeId,
    ) -> bool {
        let allow_params = ALLOW_IIFE_PARAMS && context.options.iife_params;
        let has_candidates =
            self.has_inline_candidates || (INCLUDE_DORMANT && self.dormant_written.is_some());
        if !has_candidates && !allow_params {
            return false;
        }
        if context.options.dead_code {
            if self.inline_candidate_reads.contains(node) {
                return true;
            }
            if !allow_params && !(INCLUDE_DORMANT && self.dormant_written.is_some()) {
                return false;
            }
        }
        let semantic = context.semantic;
        let Some(id) = semantic.reference_of(node) else {
            return false;
        };
        let NameResolution::Resolved(symbol) = semantic.reference(id).resolution() else {
            return false;
        };
        (!context.options.dead_code && self.inline_candidate_symbols.contains(symbol))
            || (INCLUDE_DORMANT
                && self
                    .dormant_written
                    .as_ref()
                    .is_some_and(|dormant| dormant.symbols.contains(symbol)))
            || (allow_params
                && semantic
                    .symbol(symbol)
                    .flags
                    .contains(SymbolFlags::PARAMETER))
    }

    /// Evaluates `expr` in a single pass, reporting whether it is currently a
    /// constant, may become constant once more bindings are inlined, or can
    /// never become constant.
    pub(super) fn eval<
        'a,
        const CALL_MAY_BECOME_CONSTANT: bool,
        const ALLOW_IIFE_PARAMS: bool,
        const INCLUDE_DORMANT: bool,
    >(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
    ) -> Eval<'a> {
        let options = context.options;
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => self
                .eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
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
                if context.globals_filter.contains(node)
                    && let Some(constant) = context.globals.get(&node)
                {
                    return Eval::Constant(constant.value(ast));
                }
                let may_inline = if CALL_MAY_BECOME_CONSTANT {
                    if ALLOW_IIFE_PARAMS
                        && declarations.iife_calls.is_empty()
                        && !self.moved.has_may_move()
                    {
                        self.may_inline_identifier::<false, INCLUDE_DORMANT>(context, node)
                    } else {
                        self.may_inline_identifier::<ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                            context, node,
                        )
                    }
                } else {
                    self.inline_candidate_reads.contains(node)
                };
                if may_inline {
                    Eval::Pending
                } else {
                    Eval::Never
                }
            }
            ExprData::MemberExpression(member) => {
                let node = expr.node_id();
                if self.inlined_set.contains(node)
                    && let Some(constant) = self.inlined.get(&node)
                {
                    return Eval::Constant(constant.value(ast));
                }
                if context.globals_filter.contains(node)
                    && let Some(constant) = context.globals.get(&node)
                {
                    return Eval::Constant(constant.value(ast));
                }
                if self.has_record_candidates
                    && !member.optional(ast)
                    && self.may_inline_record_member(ast, member)
                {
                    Eval::Pending
                } else {
                    Eval::Never
                }
            }
            ExprData::UnaryExpression(unary) => {
                let operator = unary.operator(ast);
                if operator == UnaryOperator::Delete {
                    Eval::Never
                } else if options.evaluate {
                    match self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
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
                    match self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                        ast,
                        context,
                        declarations,
                        binary.left(ast),
                    ) {
                        Eval::Never => Eval::Never,
                        Eval::Pending => {
                            if matches!(
                                self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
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
                            match self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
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
                match self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                    ast,
                    context,
                    declarations,
                    logical.left(ast),
                ) {
                    Eval::Constant(left) => match keeps_left(logical.operator(ast), left) {
                        Some(true) => Eval::Constant(left),
                        Some(false) => self
                            .eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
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
                match self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                    ast,
                    context,
                    declarations,
                    conditional.test(ast),
                ) {
                    Eval::Constant(test) => match test.to_boolean() {
                        Some(true) => self
                            .eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                                ast,
                                context,
                                declarations,
                                conditional.consequent(ast),
                            ),
                        Some(false) => self
                            .eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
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
                } else if options.inline
                    && self.is_potential_constant_call(ast, context, declarations, call.node_id())
                {
                    if CALL_MAY_BECOME_CONSTANT {
                        self.eval_call::<ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                            ast,
                            context,
                            declarations,
                            call,
                        )
                    } else if let Some(value) =
                        self.call_constant(ast, context, declarations, call, None, 0)
                    {
                        Eval::Constant(value)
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
                    match self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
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
                let cost = |value| substitution_length(value, options.booleans);
                match Value::template(ast, template, value, cost) {
                    Some((value, length)) if !matches!(value, Value::String(text) if quoted_length(text) > length) => {
                        Eval::Constant(value)
                    }
                    None if saw_pending
                        && template.expressions(ast).iter().skip(evaluated).all(|id| {
                            !matches!(
                                self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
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
                self.eval::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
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
    pub(super) fn constant<'a>(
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
                if context.globals_filter.contains(node)
                    && let Some(constant) = context.globals.get(&node)
                {
                    return Some(constant.value(ast));
                }
                None
            }
            ExprData::MemberExpression(_) => {
                let node = expr.node_id();
                if self.inlined_set.contains(node)
                    && let Some(constant) = self.inlined.get(&node)
                {
                    return Some(constant.value(ast));
                }
                if context.globals_filter.contains(node) {
                    context.globals.get(&node).map(|c| c.value(ast))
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
                let cost = |value| substitution_length(value, options.booleans);
                Value::template(ast, template, value, cost)
                    .filter(|(value, length)| {
                        !matches!(value, Value::String(text) if quoted_length(text) > *length)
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
    /// Checks the cheap O(1) shape preconditions for `symbol` being an inlinable
    /// local function declaration.
    fn check_inlinable_function_shape(
        &self,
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
        if !self.may_become_constant_body(ast, context, value) {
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

    /// Whether the value of `expr` can become constant when more bindings are
    /// inlined, as `Reduction::constant` computes it. Reads of bindings can.
    pub(super) fn may_become_constant(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        expr: Expr,
    ) -> bool {
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => {
                self.may_become_constant(ast, context, parenthesized.expression(ast))
            }
            ExprData::IdentifierReference(_) => true,
            ExprData::MemberExpression(member) => {
                let node = expr.node_id();
                self.inlined_set.contains(node)
                    || context.globals_filter.contains(node)
                    || self.has_record_candidates
                        && !member.optional(ast)
                        && self.may_inline_record_member(ast, member)
            }
            ExprData::UnaryExpression(unary) => {
                unary.operator(ast) != UnaryOperator::Delete
                    && self.may_become_constant(ast, context, unary.argument(ast))
            }
            ExprData::BinaryExpression(binary) => {
                self.may_become_constant(ast, context, binary.left(ast))
                    && self.may_become_constant(ast, context, binary.right(ast))
            }
            ExprData::LogicalExpression(logical) => {
                self.may_become_constant(ast, context, logical.left(ast))
            }
            ExprData::ConditionalExpression(conditional) => {
                self.may_become_constant(ast, context, conditional.test(ast))
            }
            ExprData::SequenceExpression(sequence) => sequence
                .expressions(ast)
                .iter()
                .next_back()
                .is_some_and(|id| {
                    self.may_become_constant(ast, context, ast.get_node_in_sub_range(id))
                }),
            ExprData::CallExpression(_) | ExprData::ChainExpression(_) => {
                context.dropped_calls.contains(expr.node_id())
            }
            ExprData::TemplateLiteral(template) => {
                context.options.evaluate
                    && template.expressions(ast).iter().all(|id| {
                        self.may_become_constant(ast, context, ast.get_node_in_sub_range(id))
                    })
            }
            _ => Value::of(ast, expr).is_some(),
        }
    }

    /// Whether the returned value of an inlinable function can ever evaluate to a
    /// constant in `Reduction::constant_with` for some constant parameter values.
    fn may_become_constant_body(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        expr: Expr,
    ) -> bool {
        let options = context.options;
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => {
                self.may_become_constant_body(ast, context, parenthesized.expression(ast))
            }
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::IdentifierReference(_) => true,
            ExprData::MemberExpression(member) => {
                let node = expr.node_id();
                self.inlined_set.contains(node)
                    || context.globals_filter.contains(node)
                    || self.has_record_candidates
                        && !member.optional(ast)
                        && self.may_inline_record_member(ast, member)
            }
            ExprData::UnaryExpression(unary) => {
                if unary.operator(ast) == UnaryOperator::Delete {
                    false
                } else if options.evaluate {
                    self.may_become_constant_body(ast, context, unary.argument(ast))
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
                    self.may_become_constant_body(ast, context, binary.left(ast))
                        && self.may_become_constant_body(ast, context, binary.right(ast))
                } else {
                    Value::of(ast, expr).is_some()
                }
            }
            ExprData::LogicalExpression(logical) => {
                options.dead_code && self.may_become_constant_body(ast, context, logical.left(ast))
            }
            ExprData::ConditionalExpression(conditional) => {
                options.dead_code
                    && self.may_become_constant_body(ast, context, conditional.test(ast))
            }
            ExprData::SequenceExpression(sequence) => {
                options.side_effects
                    && sequence
                        .expressions(ast)
                        .iter()
                        .next_back()
                        .is_some_and(|id| {
                            self.may_become_constant_body(
                                ast,
                                context,
                                ast.get_node_in_sub_range(id),
                            )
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
                            self.may_become_constant_body(ast, context, arg)
                        })
            }
            ExprData::ChainExpression(_) => context.dropped_calls.contains(expr.node_id()),
            ExprData::TemplateLiteral(template) => {
                if !options.evaluate {
                    Value::of(ast, expr).is_some()
                } else {
                    template.expressions(ast).iter().all(|id| {
                        self.may_become_constant_body(ast, context, ast.get_node_in_sub_range(id))
                    })
                }
            }
            _ => false,
        }
    }
}

/// Whether a logical expression evaluates to its left operand, whose value
/// is `left`, or `None` when that is unknown.
pub(in crate::compress) fn keeps_left(operator: LogicalOperator, left: Value<'_>) -> Option<bool> {
    match operator {
        LogicalOperator::And => left.to_boolean().map(|value| !value),
        LogicalOperator::Or => left.to_boolean(),
        LogicalOperator::NullishCoalescing => Some(!matches!(left, Value::Undefined | Value::Null)),
    }
}
