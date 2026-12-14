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
    NodeId, SymbolId, UnaryOperator,
};
use swc_next_ecma_semantic::{NameResolution, SymbolFlags, scope::ScopeKind};

use super::{Context, Declarations, Reduction};
use crate::compress::{
    effects::may_have_side_effects,
    iife,
    inline::noinline,
    quoted_length, substitution_length,
    value::{Value, skip_parentheses},
};

/// Lazily cached eligibility of a function declaration for `call_constant`.
#[derive(Clone, Copy)]
pub(super) enum InlinableFn {
    No,
    /// Passed cheap shape checks; `uses_function_context` and read-only checks
    /// are deferred until a call actually has all-constant arguments.
    Maybe(Function, FormalParameters, Expr),
    Yes(FormalParameters, Expr),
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
    /// Lazily checks the cheap shape preconditions for `symbol` being an
    /// inlinable local function declaration, without walking its body or uses.
    pub(super) fn may_be_inlinable_function(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        symbol: SymbolId,
    ) -> bool {
        if let Some(&cached) = self.inlinable_functions.borrow().get(&symbol) {
            return !matches!(cached, InlinableFn::No);
        }
        let state = match self.check_inlinable_function_shape(ast, context, declarations, symbol) {
            Some((function, params, value)) => InlinableFn::Maybe(function, params, value),
            None => InlinableFn::No,
        };
        self.inlinable_functions.borrow_mut().insert(symbol, state);
        !matches!(state, InlinableFn::No)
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
        let state = match self.inlinable_functions.borrow().get(&symbol).copied() {
            Some(InlinableFn::Yes(params, value)) => return Some((params, value)),
            Some(InlinableFn::No) => return None,
            Some(InlinableFn::Maybe(function, params, value)) => Some((function, params, value)),
            None => self.check_inlinable_function_shape(ast, context, declarations, symbol),
        };
        let result = state.and_then(|(function, params, value)| {
            if context.not_read_only.contains(symbol) || iife::uses_function_context(ast, function)
            {
                None
            } else {
                Some((params, value))
            }
        });
        let cached = match result {
            Some((params, value)) => InlinableFn::Yes(params, value),
            None => InlinableFn::No,
        };
        self.inlinable_functions.borrow_mut().insert(symbol, cached);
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

    /// Whether `call` could evaluate to a constant in `call_constant` once
    /// more bindings are inlined or single-use functions move.
    fn call_may_become_constant(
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
        let is_ident = match ast.expr_data(callee) {
            ExprData::IdentifierReference(_) => true,
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => false,
            _ => return false,
        };
        if !call.arguments(ast).iter().all(|id| {
            let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(id)) else {
                return false;
            };
            self.may_become_constant_init(ast, context, declarations, arg)
        }) {
            return false;
        }
        if is_ident {
            let semantic = context.semantic;
            let Some(use_id) = semantic.reference_of(callee.node_id()) else {
                return false;
            };
            let NameResolution::Resolved(symbol) = semantic.reference(use_id).resolution() else {
                return false;
            };
            if self.may_be_inlinable_function(ast, context, declarations, symbol) {
                return true;
            }
            self.moved.has_may_move()
                && !semantic
                    .symbol(symbol)
                    .flags
                    .contains(SymbolFlags::FUNCTION)
                && self.moved.may_move(symbol)
        } else {
            iife::inlinable(ast, callee).is_some()
        }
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
                    self.may_inline_identifier::<ALLOW_IIFE_PARAMS, INCLUDE_DORMANT>(context, node)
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
                } else if options.inline {
                    if let Some(value) =
                        self.call_constant(ast, context, declarations, call, None, 0)
                    {
                        Eval::Constant(value)
                    } else if CALL_MAY_BECOME_CONSTANT
                        && self.call_may_become_constant(ast, context, declarations, call)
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
