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
    FormalParameterPatternData, FormalParameters, LogicalOperator, MemberExpression, NodeId,
    NodeKind, SymbolId, UnaryOperator,
};
use swc_next_ecma_semantic::{NameResolution, SymbolFlags, scope::ScopeKind};

use super::{
    Context, Declarations, Reduction,
    declarations::{DECL_EMPTY, DECL_INDEX_MASK, DECL_TAG_DECLARATOR, DECL_TAG_MASK},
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

/// Lazily cached eligibility of a function declaration for `call_constant`.
#[derive(Clone, Copy, Default)]
pub(super) enum InlinableFn {
    #[default]
    Unknown,
    No,
    /// Passed cheap shape checks; `uses_function_context` and read-only checks
    /// are deferred until a call actually has all-constant arguments.
    Maybe(FormalParameters, Expr),
    Yes(FormalParameters, Expr),
}

/// Classification of a variable initializer during `unused_init`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ConstInit {
    /// Can never evaluate to a constant.
    Never,
    /// Can only evaluate to a constant if an unpassed IIFE/moved parameter is
    /// inlined as `undefined`.
    NeedsParam,
    /// Currently constant or may become constant via local inline candidates,
    /// globals, or inlinable calls.
    Possible,
}

impl ConstInit {
    #[inline]
    fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Never, _) | (_, Self::Never) => Self::Never,
            (Self::NeedsParam, _) | (_, Self::NeedsParam) => Self::NeedsParam,
            (Self::Possible, Self::Possible) => Self::Possible,
        }
    }
}

/// Classification of an inline candidate initializer during
/// `finish_inline_candidates` pruning.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PruneInit {
    /// Can never become constant; drop permanently.
    Drop,
    /// Depends on an unpassed parameter (or a deferred parameter-dependent
    /// binding); park in `deferred_param`.
    NeedsParam,
    /// Depends on a dormant written candidate; park in `dormant_written.dropped`.
    NeedsDormant,
    /// Keep in active `inline_candidates`.
    Keep,
}

impl PruneInit {
    #[inline]
    fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Drop, _) | (_, Self::Drop) => Self::Drop,
            (Self::NeedsParam, _) | (_, Self::NeedsParam) => Self::NeedsParam,
            (Self::NeedsDormant, _) | (_, Self::NeedsDormant) => Self::NeedsDormant,
            (Self::Keep, Self::Keep) => Self::Keep,
        }
    }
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
    /// Lazily checks the cheap shape preconditions for `symbol` (at
    /// `declarations.function_list[fn_idx]`) being an inlinable local function
    /// declaration, without walking its body or uses.
    pub(super) fn may_be_inlinable_function_at(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
        fn_idx: usize,
    ) -> bool {
        if !declarations.function_list[fn_idx].single_stmt {
            return false;
        }
        {
            let cache = self.inlinable_functions.borrow();
            if let Some(&cached) = cache.get(fn_idx) {
                match cached {
                    InlinableFn::Unknown => {}
                    InlinableFn::No => return false,
                    InlinableFn::Maybe(..) | InlinableFn::Yes(..) => return true,
                }
            }
        }
        let state = match self.check_inlinable_function_shape_at(
            ast,
            context,
            declarations,
            symbol,
            fn_idx,
        ) {
            Some((params, value)) => InlinableFn::Maybe(params, value),
            None => InlinableFn::No,
        };
        let mut cache = self.inlinable_functions.borrow_mut();
        if cache.is_empty() {
            cache.resize(declarations.function_list.len(), InlinableFn::Unknown);
        }
        cache[fn_idx] = state;
        !matches!(state, InlinableFn::No)
    }

    /// Lazily resolves whether `symbol` (at `declarations.function_list[fn_idx]`)
    /// is an eligible read-only local function declaration of a function scope
    /// that only returns a value without rest parameters.
    fn inlinable_function_at(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
        fn_idx: usize,
    ) -> Option<(FormalParameters, Expr)> {
        let entry = declarations.function_list[fn_idx];
        if !entry.single_stmt {
            return None;
        }
        let cached = self
            .inlinable_functions
            .borrow()
            .get(fn_idx)
            .copied()
            .unwrap_or(InlinableFn::Unknown);
        let (params, value) = match cached {
            InlinableFn::Yes(params, value) => return Some((params, value)),
            InlinableFn::No => return None,
            InlinableFn::Maybe(params, value) => (params, value),
            InlinableFn::Unknown => {
                match self.check_inlinable_function_shape_at(
                    ast,
                    context,
                    declarations,
                    symbol,
                    fn_idx,
                ) {
                    Some(pair) => pair,
                    None => {
                        let mut cache = self.inlinable_functions.borrow_mut();
                        if cache.is_empty() {
                            cache.resize(declarations.function_list.len(), InlinableFn::Unknown);
                        }
                        cache[fn_idx] = InlinableFn::No;
                        return None;
                    }
                }
            }
        };
        let function = entry.function?;
        let result = (!context.not_read_only.contains(symbol)
            && !iife::uses_function_context(ast, function))
        .then_some((params, value));
        let mut cache = self.inlinable_functions.borrow_mut();
        if cache.is_empty() {
            cache.resize(declarations.function_list.len(), InlinableFn::Unknown);
        }
        cache[fn_idx] = match result {
            Some((params, value)) => InlinableFn::Yes(params, value),
            None => InlinableFn::No,
        };
        result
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
        if call.optional(ast) || depth >= MAX_CALL_CONSTANT_DEPTH {
            return None;
        }
        let callee = skip_parentheses(ast, call.callee(ast));
        let is_ident = match ast.expr_data(callee) {
            ExprData::IdentifierReference(_) => true,
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => false,
            _ => return None,
        };
        // Evaluate arguments first so calls with non-constant arguments reject
        // immediately without inspecting or resolving the callee.
        let arguments = call.arguments(ast);
        let arg_len = arguments.len();
        let single_arg;
        let mut small_args;
        let mut large_args = Vec::new();
        let arg_values: &[Value<'a>] = if arg_len == 0 {
            &[]
        } else if arg_len == 1 {
            let id = arguments.iter().next().unwrap();
            let ArgumentData::Expr(argument) = ast.argument_data(ast.get_node_in_sub_range(id))
            else {
                return None;
            };
            single_arg = self.constant_with(ast, context, declarations, argument, outer, depth)?;
            std::slice::from_ref(&single_arg)
        } else {
            let mut iter = arguments.iter();
            let first_id = iter.next().unwrap();
            let ArgumentData::Expr(first_arg) =
                ast.argument_data(ast.get_node_in_sub_range(first_id))
            else {
                return None;
            };
            let first_val =
                self.constant_with(ast, context, declarations, first_arg, outer, depth)?;
            if arg_len <= 4 {
                small_args = [Value::Undefined; 4];
                small_args[0] = first_val;
                for (index, id) in iter.enumerate() {
                    let ArgumentData::Expr(argument) =
                        ast.argument_data(ast.get_node_in_sub_range(id))
                    else {
                        return None;
                    };
                    small_args[index + 1] =
                        self.constant_with(ast, context, declarations, argument, outer, depth)?;
                }
                &small_args[..arg_len]
            } else {
                large_args.reserve(arg_len);
                large_args.push(first_val);
                for id in iter {
                    let ArgumentData::Expr(argument) =
                        ast.argument_data(ast.get_node_in_sub_range(id))
                    else {
                        return None;
                    };
                    large_args.push(self.constant_with(
                        ast,
                        context,
                        declarations,
                        argument,
                        outer,
                        depth,
                    )?);
                }
                &large_args
            }
        };
        let (params, value) = if is_ident {
            let semantic = context.semantic;
            let use_id = semantic.reference_of(callee.node_id())?;
            let NameResolution::Resolved(symbol) = semantic.reference(use_id).resolution() else {
                return None;
            };
            if let Some(fn_idx) = declarations.function_index(symbol) {
                self.inlinable_function_at(ast, context, declarations, symbol, fn_idx)?
            } else if self.moved.has_candidate_functions()
                && self.moved.may_move(symbol)
                && !semantic
                    .symbol(symbol)
                    .flags
                    .contains(SymbolFlags::FUNCTION)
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
        self.constant_with(ast, context, declarations, value, nested, depth + 1)
    }

    /// Checks whether the callee of `call` can ever evaluate via `call_constant`.
    fn call_callee_may_be_constant(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        call: CallExpression,
    ) -> bool {
        if call.optional(ast) {
            return false;
        }
        let callee = skip_parentheses(ast, call.callee(ast));
        match ast.expr_data(callee) {
            ExprData::IdentifierReference(_) => {
                let semantic = context.semantic;
                let Some(use_id) = semantic.reference_of(callee.node_id()) else {
                    return false;
                };
                let NameResolution::Resolved(symbol) = semantic.reference(use_id).resolution()
                else {
                    return false;
                };
                if let Some(fn_idx) = declarations.function_index(symbol) {
                    return self.may_be_inlinable_function_at(
                        ast,
                        context,
                        declarations,
                        symbol,
                        fn_idx,
                    );
                }
                self.moved.has_may_move()
                    && self.moved.may_move(symbol)
                    && !semantic
                        .symbol(symbol)
                        .flags
                        .contains(SymbolFlags::FUNCTION)
            }
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => {
                iife::inlinable(ast, callee).is_some()
            }
            _ => false,
        }
    }

    /// Whether `call` could evaluate to a constant in `call_constant` once
    /// more bindings are inlined or single-use functions move.
    fn call_may_become_constant<const ALLOW_IIFE_PARAMS: bool, const INCLUDE_DORMANT: bool>(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        call: CallExpression,
    ) -> bool {
        if !self.call_callee_may_be_constant(ast, context, declarations, call) {
            return false;
        }
        call.arguments(ast).iter().all(|id| {
            let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(id)) else {
                return false;
            };
            !matches!(
                self.eval_inner::<true, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                    ast,
                    context,
                    declarations,
                    arg,
                    None,
                ),
                Eval::Never
            )
        })
    }

    /// Classifies whether an initializer `expr` can ever evaluate to a constant
    /// in `Reduction::constant`, distinguishing expressions that only depend on
    /// unpassed IIFE/moved parameters.
    pub(super) fn classify_const_init(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
    ) -> ConstInit {
        let options = context.options;
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => {
                self.classify_const_init(ast, context, declarations, parenthesized.expression(ast))
            }
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_) => ConstInit::Possible,
            ExprData::IdentifierReference(_) => {
                let node = expr.node_id();
                if context.globals_set.contains(node) {
                    return ConstInit::Possible;
                }
                let semantic = context.semantic;
                let Some(id) = semantic.reference_of(node) else {
                    return ConstInit::Never;
                };
                let NameResolution::Resolved(symbol) = semantic.reference(id).resolution() else {
                    return ConstInit::Never;
                };
                let raw = declarations
                    .symbol_decls
                    .get(symbol.index())
                    .copied()
                    .unwrap_or(DECL_EMPTY);
                if raw & DECL_TAG_MASK == DECL_TAG_DECLARATOR {
                    if context.in_function.contains(symbol) {
                        let (_, _, decl) =
                            declarations.declarator_list[(raw & DECL_INDEX_MASK) as usize];
                        if decl.init.is_some()
                            && !decl.is_loop_head()
                            && decl.may_be_const_init(
                                context.has_replaced_members || self.has_record_candidates,
                                !context.removed_code.is_empty(),
                            )
                        {
                            return ConstInit::Possible;
                        }
                    }
                    return ConstInit::Never;
                }
                if raw == DECL_EMPTY
                    && options.iife_params
                    && !context.not_read_only.contains(symbol)
                    && semantic
                        .symbol(symbol)
                        .flags
                        .contains(SymbolFlags::PARAMETER)
                {
                    ConstInit::NeedsParam
                } else {
                    ConstInit::Never
                }
            }
            ExprData::MemberExpression(member) => {
                if (context.has_replaced_members && context.globals_set.contains(expr.node_id()))
                    || (self.has_record_candidates
                        && !member.optional(ast)
                        && self.may_inline_record_member(ast, member))
                {
                    ConstInit::Possible
                } else {
                    ConstInit::Never
                }
            }
            ExprData::UnaryExpression(unary) => {
                if unary.operator(ast) == UnaryOperator::Delete {
                    ConstInit::Never
                } else if options.evaluate {
                    self.classify_const_init(ast, context, declarations, unary.argument(ast))
                } else if Value::of(ast, expr).is_some() {
                    ConstInit::Possible
                } else {
                    ConstInit::Never
                }
            }
            ExprData::BinaryExpression(binary) => {
                if matches!(
                    binary.operator(ast),
                    BinaryOperator::In | BinaryOperator::Instanceof
                ) {
                    ConstInit::Never
                } else if options.evaluate {
                    let left =
                        self.classify_const_init(ast, context, declarations, binary.left(ast));
                    if left == ConstInit::Never {
                        return ConstInit::Never;
                    }
                    left.and(self.classify_const_init(
                        ast,
                        context,
                        declarations,
                        binary.right(ast),
                    ))
                } else if Value::of(ast, expr).is_some() {
                    ConstInit::Possible
                } else {
                    ConstInit::Never
                }
            }
            ExprData::LogicalExpression(logical) => {
                if options.dead_code {
                    self.classify_const_init(ast, context, declarations, logical.left(ast))
                } else {
                    ConstInit::Never
                }
            }
            ExprData::ConditionalExpression(conditional) => {
                if options.dead_code {
                    self.classify_const_init(ast, context, declarations, conditional.test(ast))
                } else {
                    ConstInit::Never
                }
            }
            ExprData::SequenceExpression(sequence) => {
                if !options.side_effects {
                    return ConstInit::Never;
                }
                let mut items = sequence.expressions(ast).iter();
                let Some(last) = items.next_back() else {
                    return ConstInit::Never;
                };
                if items.any(|id| may_have_side_effects(ast, ast.get_node_in_sub_range(id))) {
                    return ConstInit::Never;
                }
                self.classify_const_init(
                    ast,
                    context,
                    declarations,
                    ast.get_node_in_sub_range(last),
                )
            }
            ExprData::CallExpression(call) => {
                if context.dropped_calls.contains(expr.node_id()) {
                    return ConstInit::Possible;
                }
                if !options.inline || call.optional(ast) {
                    return ConstInit::Never;
                }
                // Reject calls with obviously non-constant argument node kinds
                // before paying for semantic lookup on the callee.
                let arguments = call.arguments(ast);
                if !arguments.is_empty() {
                    let has_member_defines =
                        context.has_replaced_members || self.has_record_candidates;
                    let has_dropped_calls = !context.removed_code.is_empty();
                    for id in arguments.iter() {
                        let ArgumentData::Expr(arg) =
                            ast.argument_data(ast.get_node_in_sub_range(id))
                        else {
                            return ConstInit::Never;
                        };
                        if !expr_kind_may_be_const(ast, arg, has_member_defines, has_dropped_calls)
                        {
                            return ConstInit::Never;
                        }
                    }
                }
                if !self.call_callee_may_be_constant(ast, context, declarations, call) {
                    return ConstInit::Never;
                }
                let mut result = ConstInit::Possible;
                for id in arguments.iter() {
                    let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(id))
                    else {
                        return ConstInit::Never;
                    };
                    result = result.and(self.classify_const_init(ast, context, declarations, arg));
                    if result == ConstInit::Never {
                        return ConstInit::Never;
                    }
                }
                result
            }
            ExprData::ChainExpression(_) => {
                if context.dropped_calls.contains(expr.node_id()) {
                    ConstInit::Possible
                } else {
                    ConstInit::Never
                }
            }
            ExprData::TemplateLiteral(template) => {
                if template.expressions(ast).is_empty() {
                    if Value::of(ast, expr).is_some() {
                        ConstInit::Possible
                    } else {
                        ConstInit::Never
                    }
                } else if !options.evaluate {
                    ConstInit::Never
                } else {
                    let mut result = ConstInit::Possible;
                    for id in template.expressions(ast).iter() {
                        result = result.and(self.classify_const_init(
                            ast,
                            context,
                            declarations,
                            ast.get_node_in_sub_range(id),
                        ));
                        if result == ConstInit::Never {
                            return ConstInit::Never;
                        }
                    }
                    result
                }
            }
            _ => ConstInit::Never,
        }
    }

    /// Classifies an inline candidate initializer after all candidate symbols
    /// have been collected, so non-constant identifier chains can be pruned or
    /// parked before `inline_candidate_reads` is populated.
    pub(super) fn classify_prune_init(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        expr: Expr,
    ) -> PruneInit {
        let options = context.options;
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => {
                self.classify_prune_init(ast, context, parenthesized.expression(ast))
            }
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_) => PruneInit::Keep,
            ExprData::IdentifierReference(_) => {
                let node = expr.node_id();
                if context.globals_set.contains(node) {
                    return PruneInit::Keep;
                }
                let semantic = context.semantic;
                let Some(id) = semantic.reference_of(node) else {
                    return PruneInit::Drop;
                };
                let NameResolution::Resolved(symbol) = semantic.reference(id).resolution() else {
                    return PruneInit::Drop;
                };
                if self.inline_candidate_symbols.contains(symbol) {
                    PruneInit::Keep
                } else if self
                    .dormant_written
                    .as_ref()
                    .is_some_and(|dormant| dormant.symbols.contains(symbol))
                {
                    PruneInit::NeedsDormant
                } else if self
                    .deferred_param
                    .as_ref()
                    .is_some_and(|deferred| deferred.symbols.contains(symbol))
                {
                    PruneInit::NeedsParam
                } else {
                    PruneInit::Drop
                }
            }
            ExprData::MemberExpression(member) => {
                if (context.has_replaced_members && context.globals_set.contains(expr.node_id()))
                    || (self.has_record_candidates
                        && !member.optional(ast)
                        && self.may_inline_record_member(ast, member))
                {
                    PruneInit::Keep
                } else {
                    PruneInit::Drop
                }
            }
            ExprData::UnaryExpression(unary) => {
                if unary.operator(ast) == UnaryOperator::Delete {
                    PruneInit::Drop
                } else if options.evaluate {
                    self.classify_prune_init(ast, context, unary.argument(ast))
                } else if Value::of(ast, expr).is_some() {
                    PruneInit::Keep
                } else {
                    PruneInit::Drop
                }
            }
            ExprData::BinaryExpression(binary) => {
                if matches!(
                    binary.operator(ast),
                    BinaryOperator::In | BinaryOperator::Instanceof
                ) {
                    PruneInit::Drop
                } else if options.evaluate {
                    let left = self.classify_prune_init(ast, context, binary.left(ast));
                    if left == PruneInit::Drop {
                        return PruneInit::Drop;
                    }
                    left.and(self.classify_prune_init(ast, context, binary.right(ast)))
                } else if Value::of(ast, expr).is_some() {
                    PruneInit::Keep
                } else {
                    PruneInit::Drop
                }
            }
            ExprData::LogicalExpression(logical) => {
                if options.dead_code {
                    self.classify_prune_init(ast, context, logical.left(ast))
                } else {
                    PruneInit::Drop
                }
            }
            ExprData::ConditionalExpression(conditional) => {
                if options.dead_code {
                    self.classify_prune_init(ast, context, conditional.test(ast))
                } else {
                    PruneInit::Drop
                }
            }
            ExprData::SequenceExpression(sequence) => {
                if !options.side_effects {
                    return PruneInit::Drop;
                }
                let mut items = sequence.expressions(ast).iter();
                let Some(last) = items.next_back() else {
                    return PruneInit::Drop;
                };
                self.classify_prune_init(ast, context, ast.get_node_in_sub_range(last))
            }
            ExprData::CallExpression(call) => {
                if context.dropped_calls.contains(expr.node_id()) {
                    return PruneInit::Keep;
                }
                let mut result = PruneInit::Keep;
                for id in call.arguments(ast).iter() {
                    let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(id))
                    else {
                        return PruneInit::Drop;
                    };
                    result = result.and(self.classify_prune_init(ast, context, arg));
                    if result == PruneInit::Drop {
                        return PruneInit::Drop;
                    }
                }
                result
            }
            ExprData::ChainExpression(_) => {
                if context.dropped_calls.contains(expr.node_id()) {
                    PruneInit::Keep
                } else {
                    PruneInit::Drop
                }
            }
            ExprData::TemplateLiteral(template) => {
                if template.expressions(ast).is_empty() {
                    PruneInit::Keep
                } else {
                    let mut result = PruneInit::Keep;
                    for id in template.expressions(ast).iter() {
                        result = result.and(self.classify_prune_init(
                            ast,
                            context,
                            ast.get_node_in_sub_range(id),
                        ));
                        if result == PruneInit::Drop {
                            return PruneInit::Drop;
                        }
                    }
                    result
                }
            }
            _ => PruneInit::Drop,
        }
    }

    #[inline]
    fn may_inline_record_member(&self, ast: &Ast<'_>, member: MemberExpression) -> bool {
        let object = skip_parentheses(ast, member.object(ast));
        matches!(ast.expr_data(object), ExprData::IdentifierReference(_))
            && self.record_candidate_reads.contains(object.node_id())
    }

    #[inline]
    fn may_inline_identifier<const ALLOW_IIFE_PARAMS: bool, const INCLUDE_DORMANT: bool>(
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
        let semantic = context.semantic;
        let Some(id) = semantic.reference_of(node) else {
            return false;
        };
        let NameResolution::Resolved(symbol) = semantic.reference(id).resolution() else {
            return false;
        };
        self.inline_candidate_symbols.contains(symbol)
            || (INCLUDE_DORMANT
                && self
                    .dormant_written
                    .as_ref()
                    .is_some_and(|dormant| dormant.symbols.contains(symbol)))
            || (allow_params
                && (semantic
                    .symbol(symbol)
                    .flags
                    .contains(SymbolFlags::PARAMETER)
                    || self
                        .deferred_param
                        .as_ref()
                        .is_some_and(|deferred| deferred.symbols.contains(symbol))))
    }

    /// Evaluates `expr` in a single pass, reporting whether it is currently a
    /// constant, may become constant once more bindings are inlined, or can
    /// never become constant.
    #[inline]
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
        self.eval_inner::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
            ast,
            context,
            declarations,
            expr,
            None,
        )
    }

    /// Evaluates a branch test expression, reusing decisions already recorded
    /// for child `LogicalExpression` and `ConditionalExpression` nodes in the
    /// current post-order pass.
    #[inline]
    pub(super) fn eval_branch<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
        undecided_pending: &IdSet<NodeId>,
        undecided_never: &IdSet<NodeId>,
    ) -> Eval<'a> {
        self.eval_inner::<false, false, false>(
            ast,
            context,
            declarations,
            expr,
            Some((undecided_pending, undecided_never)),
        )
    }

    fn eval_inner<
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
        undecided: Option<(&IdSet<NodeId>, &IdSet<NodeId>)>,
    ) -> Eval<'a> {
        let options = context.options;
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(parenthesized) => self
                .eval_inner::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                    ast,
                    context,
                    declarations,
                    parenthesized.expression(ast),
                    undecided,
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
                if context.globals_set.contains(node)
                    && let Some(constant) = context.globals.get(&node)
                {
                    return Eval::Constant(constant.value(ast));
                }
                let may_inline = if CALL_MAY_BECOME_CONSTANT {
                    self.may_inline_identifier::<ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(context, node)
                } else {
                    self.has_inline_candidates && self.inline_candidate_reads.contains(node)
                };
                if may_inline {
                    Eval::Pending
                } else {
                    Eval::Never
                }
            }
            ExprData::MemberExpression(member) => {
                let node = expr.node_id();
                if self.has_inlined_members
                    && self.inlined_set.contains(node)
                    && let Some(constant) = self.inlined.get(&node)
                {
                    return Eval::Constant(constant.value(ast));
                }
                if context.has_replaced_members
                    && context.globals_set.contains(node)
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
                    match self
                        .eval_inner::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                            ast,
                            context,
                            declarations,
                            unary.argument(ast),
                            undecided,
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
                    match self
                        .eval_inner::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                            ast,
                            context,
                            declarations,
                            binary.left(ast),
                            undecided,
                        ) {
                        Eval::Never => Eval::Never,
                        Eval::Pending => {
                            if matches!(
                                self.eval_inner::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                                    ast,
                                    context,
                                    declarations,
                                    binary.right(ast),
                                    undecided,
                                ),
                                Eval::Never
                            ) {
                                Eval::Never
                            } else {
                                Eval::Pending
                            }
                        }
                        Eval::Constant(left) => {
                            match self.eval_inner::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                                ast,
                                context,
                                declarations,
                                binary.right(ast),
                                undecided,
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
                if let Some((undecided_pending, undecided_never)) = undecided {
                    let id = expr.node_id();
                    if undecided_never.contains(id) {
                        return Eval::Never;
                    }
                    if undecided_pending.contains(id) {
                        return Eval::Pending;
                    }
                }
                match self
                    .eval_inner::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                        ast,
                        context,
                        declarations,
                        logical.left(ast),
                        undecided,
                    ) {
                    Eval::Constant(left) => match keeps_left(logical.operator(ast), left) {
                        Some(true) => Eval::Constant(left),
                        Some(false) => self
                            .eval_inner::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                                ast,
                                context,
                                declarations,
                                logical.right(ast),
                                undecided,
                            ),
                        None => Eval::Never,
                    },
                    other => other,
                }
            }
            ExprData::ConditionalExpression(conditional) if options.dead_code => {
                match self
                    .eval_inner::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                        ast,
                        context,
                        declarations,
                        conditional.test(ast),
                        undecided,
                    ) {
                    Eval::Constant(test) => match test.to_boolean() {
                        Some(true) => self
                            .eval_inner::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                                ast,
                                context,
                                declarations,
                                conditional.consequent(ast),
                                undecided,
                            ),
                        Some(false) => self
                            .eval_inner::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                                ast,
                                context,
                                declarations,
                                conditional.alternate(ast),
                                undecided,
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
                    if let Some(value) =
                        self.call_constant(ast, context, declarations, call, None, 0)
                    {
                        Eval::Constant(value)
                    } else if CALL_MAY_BECOME_CONSTANT
                        && self.call_may_become_constant::<ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                            ast,
                            context,
                            declarations,
                            call,
                        )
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
                    match self
                        .eval_inner::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                            ast,
                            context,
                            declarations,
                            expr,
                            undecided,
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
                                self.eval_inner::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                                    ast,
                                    context,
                                    declarations,
                                    ast.get_node_in_sub_range(id),
                                    undecided,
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
                self.eval_inner::<CALL_MAY_BECOME_CONSTANT, ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(
                    ast,
                    context,
                    declarations,
                    ast.get_node_in_sub_range(last),
                    undecided,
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
                if context.globals_set.contains(node)
                    && let Some(constant) = context.globals.get(&node)
                {
                    return Some(constant.value(ast));
                }
                None
            }
            ExprData::MemberExpression(_) => {
                let node = expr.node_id();
                if self.has_inlined_members
                    && self.inlined_set.contains(node)
                    && let Some(constant) = self.inlined.get(&node)
                {
                    return Some(constant.value(ast));
                }
                if context.has_replaced_members && context.globals_set.contains(node) {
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
    /// Checks the cheap O(1) shape preconditions for `symbol` (at
    /// `declarations.function_list[fn_idx]`) being an inlinable local function
    /// declaration.
    fn check_inlinable_function_shape_at(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
        fn_idx: usize,
    ) -> Option<(FormalParameters, Expr)> {
        let semantic = context.semantic;
        let info = semantic.symbol(symbol);
        let flags = info.flags;
        if !flags.contains(SymbolFlags::FUNCTION)
            || flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
            || !context.in_function.contains(symbol)
            || context.dynamic.contains(semantic, symbol)
        {
            return None;
        }
        if semantic.declaration_ids(symbol).len() != 1 {
            return None;
        }
        let declaration = semantic.declaration(info.declaration);
        if !matches!(
            semantic.scope(declaration.scope).kind,
            ScopeKind::Function | ScopeKind::FunctionBody
        ) {
            return None;
        }
        let entry = declarations.function_list[fn_idx];
        let (binding, Some(function)) = (entry.binding, entry.function) else {
            return None;
        };
        if binding != declaration.node {
            return None;
        }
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
        Some((params, value))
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
                (self.has_inlined_members && self.inlined_set.contains(node))
                    || (context.has_replaced_members && context.globals_set.contains(node))
                    || (self.has_record_candidates
                        && !member.optional(ast)
                        && self.may_inline_record_member(ast, member))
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
                (self.has_inlined_members && self.inlined_set.contains(node))
                    || (context.has_replaced_members && context.globals_set.contains(node))
                    || (self.has_record_candidates
                        && !member.optional(ast)
                        && self.may_inline_record_member(ast, member))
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

/// Fast node-kind filter for whether `expr` can possibly evaluate to a
/// constant in `classify_const_init`, without touching `Semantic`.
#[inline]
fn expr_kind_may_be_const(
    ast: &Ast<'_>,
    expr: Expr,
    has_member_defines: bool,
    has_dropped_calls: bool,
) -> bool {
    match ast.node_kind(expr.node_id()) {
        NodeKind::ParenthesizedExpression
        | NodeKind::StringLiteral
        | NodeKind::NumericLiteral
        | NodeKind::BigIntLiteral
        | NodeKind::BooleanLiteral
        | NodeKind::NullLiteral
        | NodeKind::IdentifierReference
        | NodeKind::UnaryExpression
        | NodeKind::BinaryExpression
        | NodeKind::LogicalExpression
        | NodeKind::ConditionalExpression
        | NodeKind::SequenceExpression
        | NodeKind::CallExpression
        | NodeKind::TemplateLiteral => true,
        NodeKind::MemberExpression => has_member_defines,
        NodeKind::ChainExpression => has_dropped_calls,
        _ => false,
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
