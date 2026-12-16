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
    FormalParameterPatternData, FormalParameters, Function, FunctionBody, IdentifierReference,
    JsxAttributeItemData, JsxAttributeValueData, JsxChild, JsxChildData, JsxElement,
    JsxElementName, JsxElementNameData, JsxExpression, JsxExpressionData,
    JsxMemberExpressionObjectData, MetaProperty, NodeId, ObjectPattern, ObjectPropertyKind,
    ObjectPropertyKindData, PropertyKey, PropertyKeyData, SimpleAssignmentTarget,
    SimpleAssignmentTargetData, Span, StaticBlock, Stmt, StmtData, SubRange, Super, ThisExpression,
    UnaryOperator, VariableDeclaration, VariableKind, Visit, VisitWith,
};

use super::{
    Compressor,
    booleans::{Flags, KEPT_MEMBER, NAMING_POSITION, REFERENCE_POSITION, TYPEOF_MEMBER},
    reduce::{self, Declarations, Reduction},
    undefined,
    value::{Value, skip_parentheses},
};
use crate::{id_set::IdSet, node_flags::EXPR_CLONE_MOVABLE};

/// Precomputed state for `inline` that cannot be derived locally at a call
/// site: kept IIFE initializers and reads blocked from moving out of their
/// enclosing execution container.
#[derive(Default)]
pub(super) struct Inline {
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

impl Inline {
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

    /// Collects kept function-returning IIFE initializers and blocked reads
    /// before the traversal. Parameter reads are resolved lazily in
    /// `Compressor::inline_call` only for calls whose compressed body actually
    /// collapses to an inlineable form.
    pub(super) fn build(ast: &Ast<'_>, declarations: &Declarations, reduction: &Reduction) -> Self {
        let mut inline = Self::default();
        let moved_nested = reduction.moved.nested_uses();
        let blocked_len = reduction.nested_collapse_reads.len() + moved_nested.len();
        if blocked_len > 0 {
            inline.blocked_containers.reserve(blocked_len);
            for &(node, container) in reduction.nested_collapse_reads.iter().chain(moved_nested) {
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
        inline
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

/// Whether a call of `callee` can become its body: a function or arrow
/// function whose body is one expression, one `return`, or empty.
pub(super) fn has_inlinable_body(ast: &Ast<'_>, callee: Expr) -> bool {
    match ast.expr_data(callee) {
        ExprData::Function(function) if !function.generator(ast) && !function.r#async(ast) => {
            body_outcome(ast, function.body(ast)).is_some()
        }
        ExprData::ArrowFunctionExpression(arrow) if !arrow.r#async(ast) => {
            match ast.arrow_function_body_data(arrow.body(ast)) {
                ArrowFunctionBodyData::Expr(_) => true,
                ArrowFunctionBodyData::FunctionBody(body) => body_outcome(ast, body).is_some(),
            }
        }
        _ => false,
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
        if params.rest(ast).is_some()
            || params.kind(ast) == FormalParameterKind::UniqueFormalParameters
            || self.candidates.inline.kept.contains(call.node_id())
        {
            return None;
        }
        let is_void_or_unused = unused || !matches!(body, InlinedBody::Value(_));
        // Keep `/* @__PURE__ */` calls intact when their result is unused or
        // void so `drop_value` can eliminate the call and its body together.
        if is_void_or_unused && self.candidates.pure_calls.contains(call.node_id()) {
            return None;
        }
        let items = params.items(ast);
        let param_count = items.len();
        if param_count > 128 {
            return None;
        }
        let arguments = call.arguments(ast);
        let arg_count = arguments.len();
        let value_expr = match body {
            InlinedBody::Value(expr) | InlinedBody::VoidExpr(expr) => Some(expr),
            InlinedBody::Empty => None,
        };

        // Extra arguments without a matching parameter are dropped; reject
        // immediately if any is spread or non-constant.
        for index in param_count..arg_count {
            match ast.argument_data(arguments.get_node(ast, index).unwrap()) {
                ArgumentData::Expr(arg) if is_constant(ast, arg) => {}
                _ => return None,
            }
        }

        // Validate parameters and arguments in O(1) before walking the body:
        // every parameter must be a unique simple binding identifier (not
        // `__proto__`/`await`/`yield`), and every supplied argument must be
        // movable (or constant when the body is empty).
        let mut param_names_inline = [""; 8];
        let mut param_args_inline = [None; 8];
        let mut param_const_inline = [false; 8];
        let mut param_names_heap: Vec<&str> = Vec::new();
        let mut param_args_heap: Vec<Option<Expr>> = Vec::new();
        let mut param_const_heap: Vec<bool> = Vec::new();
        let use_heap_params = param_count > 8;
        if use_heap_params {
            param_names_heap.reserve(param_count);
            param_args_heap.reserve(param_count);
            param_const_heap.reserve(param_count);
        }
        let mut has_param_decorators = false;
        for index in 0..param_count {
            let argument = match arguments
                .get_node(ast, index)
                .map(|id| ast.argument_data(id))
            {
                Some(ArgumentData::Expr(argument)) => {
                    let is_const = is_constant(ast, argument);
                    if value_expr.is_none() {
                        if !is_const {
                            return None;
                        }
                    } else if !is_const && !self.is_movable_argument(ast, argument) {
                        return None;
                    }
                    Some((argument, is_const))
                }
                Some(ArgumentData::SpreadElement(_)) => return None,
                None => None,
            };
            let item = items.get_node(ast, index).unwrap();
            let FormalParameterItemData::FormalParameter(parameter) =
                ast.formal_parameter_item_data(item)
            else {
                return None;
            };
            if parameter.initializer(ast).is_some() {
                return None;
            }
            if !parameter.decorators(ast).is_empty() {
                has_param_decorators = true;
            }
            let FormalParameterPatternData::BindingIdentifier(binding) =
                ast.formal_parameter_pattern_data(parameter.pattern(ast))
            else {
                return None;
            };
            let name = ast.get_utf8(binding.name(ast));
            let len = name.len();
            if (len == 9 && name == "__proto__") || (len == 5 && matches!(name, "await" | "yield"))
            {
                return None;
            }
            let prev_names: &[&str] = if use_heap_params {
                &param_names_heap
            } else {
                &param_names_inline[..index]
            };
            if prev_names.contains(&name) {
                return None;
            }
            let (arg_expr, arg_const) = match argument {
                Some((expr, is_const)) => (Some(expr), is_const),
                None => (None, true),
            };
            if use_heap_params {
                param_names_heap.push(name);
                param_args_heap.push(arg_expr);
                param_const_heap.push(arg_const);
            } else {
                param_names_inline[index] = name;
                param_args_inline[index] = arg_expr;
                param_const_inline[index] = arg_const;
            }
        }
        let param_names: &[&str] = if use_heap_params {
            &param_names_heap
        } else {
            &param_names_inline[..param_count]
        };
        let param_args: &[Option<Expr>] = if use_heap_params {
            &param_args_heap
        } else {
            &param_args_inline[..param_count]
        };
        let param_const: &[bool] = if use_heap_params {
            &param_const_heap
        } else {
            &param_const_inline[..param_count]
        };

        if !ast.comments().is_empty() && super::inline::noinline(ast, ast.span(call.node_id())) {
            return None;
        }
        if is_void_or_unused
            && super::effects::pure_arguments(ast, Expr::CallExpression(call)).is_some()
        {
            return None;
        }
        if has_param_decorators && has_disallowed_inline_body(ast, callee, params, None) {
            return None;
        }
        let Some(value) = value_expr else {
            return Some(undefined(ast, ast.span(call.node_id())));
        };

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

        // Single fused pass over `value`: checks function context, direct
        // `eval`, `await`/`yield`, `with`, blocked reads, and collects all
        // unshadowed parameter reads while rejecting writes, `delete`, and
        // non-transparent nested references.
        let active_mask: u128 = if param_count == 128 {
            u128::MAX
        } else {
            (1u128 << param_count) - 1
        };
        let mut read_counts_inline = [0u32; 8];
        let mut read_counts_heap: Vec<u32> = if use_heap_params {
            vec![0; param_count]
        } else {
            Vec::new()
        };
        let mut reads_inline = [(0u8, NodeId::from_raw(0)); 8];
        let mut reads_inline_len = 0usize;
        let mut reads_heap: Vec<(u8, NodeId)> = Vec::new();
        let (has_nested_read, saw_blocked_droppable, saw_blocked_typeof) = {
            let read_counts: &mut [u32] = if use_heap_params {
                &mut read_counts_heap
            } else {
                &mut read_counts_inline[..param_count]
            };
            let check_blocked = self.candidates.inline.has_blocked;
            let mut analyzer = AnalyzeInline {
                ast,
                own_context: !is_arrow,
                param_names,
                param_const,
                active: active_mask,
                nest_mode: NestMode::Top,
                read_counts,
                reads_inline: &mut reads_inline,
                reads_inline_len: &mut reads_inline_len,
                reads_heap: &mut reads_heap,
                has_nested_read: false,
                check_blocked,
                blocked: &self.candidates.inline.blocked,
                containers: &self.candidates.inline.blocked_containers,
                pure_calls: &self.candidates.pure_calls,
                nesting: &self.nesting,
                inner_nesting: Vec::new(),
                discarded: check_blocked && unused && matches!(body, InlinedBody::Value(_)),
                in_droppable: check_blocked && (unused || !matches!(body, InlinedBody::Value(_))),
                in_typeof: false,
                saw_blocked_droppable: false,
                saw_blocked_typeof: false,
                aborted: false,
            };
            value.visit_with(&mut analyzer);
            if analyzer.aborted {
                return None;
            }
            (
                analyzer.has_nested_read,
                analyzer.saw_blocked_droppable,
                analyzer.saw_blocked_typeof,
            )
        };

        let read_counts: &[u32] = if use_heap_params {
            &read_counts_heap
        } else {
            &read_counts_inline[..param_count]
        };
        let mut extra_cost: isize = 0;
        let mut has_constant_arg = false;
        let mut total_replacements: usize = 0;
        for index in 0..param_count {
            let count = read_counts[index];
            match (param_args[index], count) {
                (None, 0) => {}
                (Some(_), 0) => {
                    if !param_const[index] {
                        return None;
                    }
                }
                (None, 1) => {
                    total_replacements += 1;
                    has_constant_arg = true;
                }
                (Some(_), 1) => {
                    total_replacements += 1;
                    if param_const[index] {
                        has_constant_arg = true;
                    }
                }
                (None, many) => {
                    let c = many as isize;
                    let param_len = param_names[index].len() as isize;
                    let arg_cost = "void 0".len() as isize;
                    extra_cost += c * arg_cost - (c * param_len + param_len);
                    total_replacements += many as usize;
                    has_constant_arg = true;
                }
                (Some(argument), many) => {
                    let arg_cost = movable_cost(ast, argument, self.options.booleans)? as isize;
                    let c = many as isize;
                    let param_len = param_names[index].len() as isize;
                    extra_cost += c * arg_cost - (c * param_len + param_len + arg_cost);
                    total_replacements += many as usize;
                    if param_const[index] {
                        has_constant_arg = true;
                    }
                }
            }
        }
        if extra_cost > wrapper_savings {
            return None;
        }
        let has_substitution = total_replacements > 0;
        if (saw_blocked_droppable && has_constant_arg) || (saw_blocked_typeof && has_substitution) {
            return None;
        }
        let substituted = if total_replacements == 0 {
            value
        } else {
            let mut replacements = Replacements::with_capacity(total_replacements);
            let mut used_first_mask = 0u128;
            let reads_slice: &[(u8, NodeId)] = if reads_heap.is_empty() {
                &reads_inline[..reads_inline_len]
            } else {
                &reads_heap
            };
            for &(param_idx, read_node) in reads_slice {
                let idx = param_idx as usize;
                let expr = match param_args[idx] {
                    None => undefined(ast, ast.span(read_node)),
                    Some(argument) => {
                        let bit = 1u128 << idx;
                        if used_first_mask & bit == 0 {
                            used_first_mask |= bit;
                            argument
                        } else {
                            self.clone_movable(ast, argument, ast.span(read_node))
                        }
                    }
                };
                replacements.insert(read_node, expr);
            }
            let mut substitute = Substitute {
                compressor: self,
                replacements,
                has_nested: has_nested_read,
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
                self.candidates
                    .inline
                    .record_cloned_blocked(orig_id, new_id);
                self.candidates
                    .flags
                    .copy_expr_flags(orig_id, new_id, EXPR_CLONE_MOVABLE);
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
                self.candidates.flags.is_collapse_stable(argument.node_id())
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum NestMode {
    /// Directly inside the inlined expression.
    Top,
    /// Inside one or more nested transparent IIFE callees (only constant
    /// arguments may substitute here).
    Transparent,
    /// Inside a non-transparent nested function, class, or static block (any
    /// unshadowed reference to a parameter disqualifies inlining).
    Opaque,
}

/// Single fused pass over an inlineable body expression that simultaneously:
/// - checks disallowed function context (`this`, `arguments`, `super`,
///   `new.target`), direct `eval`, `await`/`yield`, and `with`,
/// - checks `blocked` reads that must stay nested or avoid folding/dropping,
/// - collects unshadowed parameter reads while rejecting parameter writes,
///   `delete` operands, and non-transparent nested references.
struct AnalyzeInline<'a, 'b> {
    ast: &'b Ast<'a>,
    own_context: bool,
    param_names: &'b [&'b str],
    param_const: &'b [bool],
    /// Bit `i` is set while parameter `i` is not shadowed by an enclosing
    /// nested scope inside the body expression.
    active: u128,
    nest_mode: NestMode,
    read_counts: &'b mut [u32],
    reads_inline: &'b mut [(u8, NodeId); 8],
    reads_inline_len: &'b mut usize,
    reads_heap: &'b mut Vec<(u8, NodeId)>,
    has_nested_read: bool,
    check_blocked: bool,
    blocked: &'b IdSet<NodeId>,
    containers: &'b FxHashMap<NodeId, Option<NodeId>>,
    pure_calls: &'b IdSet<NodeId>,
    nesting: &'b [NodeId],
    inner_nesting: Vec<NodeId>,
    discarded: bool,
    in_droppable: bool,
    in_typeof: bool,
    saw_blocked_droppable: bool,
    saw_blocked_typeof: bool,
    aborted: bool,
}

impl<'a> AnalyzeInline<'a, '_> {
    #[inline]
    fn find_param(&self, name: &str) -> Option<usize> {
        if self.active == 0 {
            return None;
        }
        let len = name.len();
        let mut mask = self.active;
        while mask != 0 {
            let idx = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let param = self.param_names[idx];
            if param.len() == len && param == name {
                return Some(idx);
            }
        }
        None
    }

    #[inline]
    fn shadow_name(&mut self, name: &str) {
        if self.active == 0 {
            return;
        }
        if let Some(idx) = self.find_param(name) {
            self.active &= !(1u128 << idx);
        }
    }

    fn shadow_binding_identifier(&mut self, ident: BindingIdentifier) {
        if self.active != 0 {
            self.shadow_name(self.ast.get_utf8(ident.name(self.ast)));
        }
    }

    fn shadow_binding_pattern(&mut self, pattern: BindingPattern) {
        if self.active == 0 {
            return;
        }
        let ast = self.ast;
        match ast.binding_pattern_data(pattern) {
            BindingPatternData::BindingIdentifier(ident) => self.shadow_binding_identifier(ident),
            BindingPatternData::SimpleAssignmentTarget(_) => {}
            BindingPatternData::AssignmentPattern(assign) => {
                self.shadow_binding_pattern(assign.left(ast));
            }
            BindingPatternData::BindingRestElement(rest) => {
                self.shadow_binding_pattern(rest.argument(ast));
            }
            BindingPatternData::ArrayPattern(array) => self.shadow_array_pattern(array),
            BindingPatternData::ObjectPattern(object) => self.shadow_object_pattern(object),
        }
    }

    fn shadow_array_pattern(&mut self, array: ArrayPattern) {
        let ast = self.ast;
        for slot in array.elements(ast).iter() {
            if self.active == 0 {
                return;
            }
            if let Some(elem) = ast.get_node_in_sub_range(slot) {
                self.shadow_binding_pattern(elem);
            }
        }
        if let Some(rest) = array.rest(ast) {
            self.shadow_binding_pattern(rest.argument(ast));
        }
    }

    fn shadow_object_pattern(&mut self, object: ObjectPattern) {
        let ast = self.ast;
        for slot in object.properties(ast).iter() {
            if self.active == 0 {
                return;
            }
            let prop = ast.get_node_in_sub_range(slot);
            self.shadow_binding_pattern(prop.value(ast));
        }
        if let Some(rest) = object.rest(ast) {
            self.shadow_binding_pattern(rest.argument(ast));
        }
    }

    fn shadow_formal_parameter_pattern(&mut self, pattern: FormalParameterPattern) {
        if self.active == 0 {
            return;
        }
        match self.ast.formal_parameter_pattern_data(pattern) {
            FormalParameterPatternData::BindingIdentifier(ident) => {
                self.shadow_binding_identifier(ident);
            }
            FormalParameterPatternData::ArrayPattern(array) => self.shadow_array_pattern(array),
            FormalParameterPatternData::ObjectPattern(object) => self.shadow_object_pattern(object),
        }
    }

    fn shadow_formal_parameters(&mut self, params: FormalParameters) {
        if self.active == 0 {
            return;
        }
        let ast = self.ast;
        for slot in params.items(ast).iter() {
            if self.active == 0 {
                return;
            }
            match ast.formal_parameter_item_data(ast.get_node_in_sub_range(slot)) {
                FormalParameterItemData::FormalParameter(param) => {
                    self.shadow_formal_parameter_pattern(param.pattern(ast));
                }
                FormalParameterItemData::TsParameterProperty(prop) => {
                    self.shadow_formal_parameter_pattern(prop.parameter(ast).pattern(ast));
                }
            }
        }
        if let Some(rest) = params.rest(ast) {
            self.shadow_formal_parameter_pattern(rest.argument(ast));
        }
    }

    fn shadow_var_decl(&mut self, decl: VariableDeclaration) {
        let ast = self.ast;
        for slot in decl.declarators(ast).iter() {
            if self.active == 0 {
                return;
            }
            let declarator = ast.get_node_in_sub_range(slot);
            self.shadow_binding_pattern(declarator.id(ast));
        }
    }

    /// Shadows direct lexical declarations (`let`/`const`/`using`/`class`/
    /// `function`) in a statement list.
    fn shadow_lexical_decls(&mut self, list: SubRange<Stmt>) {
        if self.active == 0 {
            return;
        }
        let ast = self.ast;
        for slot in list.iter() {
            if self.active == 0 {
                return;
            }
            if let StmtData::Declaration(decl) = ast.stmt_data(ast.get_node_in_sub_range(slot)) {
                match ast.decl_data(decl) {
                    DeclData::VariableDeclaration(var) if var.kind(ast) != VariableKind::Var => {
                        self.shadow_var_decl(var);
                    }
                    DeclData::Function(func) => {
                        if let Some(id) = func.id(ast) {
                            self.shadow_binding_identifier(id);
                        }
                    }
                    DeclData::Class(class) => {
                        if let Some(id) = class.id(ast) {
                            self.shadow_binding_identifier(id);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Shadows function-scoped declarations (`var` anywhere in the body not
    /// crossing nested functions/classes, plus top-level lexical and function
    /// declarations in `list`).
    fn shadow_hoisted_in_body(&mut self, list: SubRange<Stmt>) {
        if self.active == 0 {
            return;
        }
        let ast = self.ast;
        for slot in list.iter() {
            if self.active == 0 {
                return;
            }
            let stmt = ast.get_node_in_sub_range(slot);
            if let StmtData::Declaration(decl) = ast.stmt_data(stmt) {
                match ast.decl_data(decl) {
                    DeclData::VariableDeclaration(var) => self.shadow_var_decl(var),
                    DeclData::Function(func) => {
                        if let Some(id) = func.id(ast) {
                            self.shadow_binding_identifier(id);
                        }
                    }
                    DeclData::Class(class) => {
                        if let Some(id) = class.id(ast) {
                            self.shadow_binding_identifier(id);
                        }
                    }
                    _ => {}
                }
            } else {
                self.shadow_hoisted_vars_in_stmt(stmt);
            }
        }
    }

    fn shadow_hoisted_vars_in_stmt(&mut self, stmt: Stmt) {
        if self.active == 0 {
            return;
        }
        let ast = self.ast;
        match ast.stmt_data(stmt) {
            StmtData::Declaration(decl) => {
                if let DeclData::VariableDeclaration(var) = ast.decl_data(decl)
                    && var.kind(ast) == VariableKind::Var
                {
                    self.shadow_var_decl(var);
                }
            }
            StmtData::BlockStatement(block) => {
                for slot in block.body(ast).iter() {
                    self.shadow_hoisted_vars_in_stmt(ast.get_node_in_sub_range(slot));
                }
            }
            StmtData::IfStatement(s) => {
                self.shadow_hoisted_vars_in_stmt(s.consequent(ast));
                if let Some(alt) = s.alternate(ast) {
                    self.shadow_hoisted_vars_in_stmt(alt);
                }
            }
            StmtData::WhileStatement(s) => self.shadow_hoisted_vars_in_stmt(s.body(ast)),
            StmtData::DoWhileStatement(s) => self.shadow_hoisted_vars_in_stmt(s.body(ast)),
            StmtData::ForStatement(s) => {
                if let Some(init) = s.init(ast)
                    && let ForStatementInitData::VariableDeclaration(var) =
                        ast.for_statement_init_data(init)
                    && var.kind(ast) == VariableKind::Var
                {
                    self.shadow_var_decl(var);
                }
                self.shadow_hoisted_vars_in_stmt(s.body(ast));
            }
            StmtData::ForInStatement(s) => {
                if let ForStatementLeftData::VariableDeclaration(var) =
                    ast.for_statement_left_data(s.left(ast))
                    && var.kind(ast) == VariableKind::Var
                {
                    self.shadow_var_decl(var);
                }
                self.shadow_hoisted_vars_in_stmt(s.body(ast));
            }
            StmtData::ForOfStatement(s) => {
                if let ForStatementLeftData::VariableDeclaration(var) =
                    ast.for_statement_left_data(s.left(ast))
                    && var.kind(ast) == VariableKind::Var
                {
                    self.shadow_var_decl(var);
                }
                self.shadow_hoisted_vars_in_stmt(s.body(ast));
            }
            StmtData::SwitchStatement(s) => {
                for slot in s.cases(ast).iter() {
                    let case = ast.get_node_in_sub_range(slot);
                    for stmt_slot in case.consequent(ast).iter() {
                        self.shadow_hoisted_vars_in_stmt(ast.get_node_in_sub_range(stmt_slot));
                    }
                }
            }
            StmtData::TryStatement(s) => {
                for slot in s.block(ast).body(ast).iter() {
                    self.shadow_hoisted_vars_in_stmt(ast.get_node_in_sub_range(slot));
                }
                if let Some(handler) = s.handler(ast) {
                    for slot in handler.body(ast).body(ast).iter() {
                        self.shadow_hoisted_vars_in_stmt(ast.get_node_in_sub_range(slot));
                    }
                }
                if let Some(finalizer) = s.finalizer(ast) {
                    for slot in finalizer.body(ast).iter() {
                        self.shadow_hoisted_vars_in_stmt(ast.get_node_in_sub_range(slot));
                    }
                }
            }
            StmtData::LabeledStatement(s) => self.shadow_hoisted_vars_in_stmt(s.body(ast)),
            StmtData::WithStatement(s) => self.shadow_hoisted_vars_in_stmt(s.body(ast)),
            _ => {}
        }
    }

    #[inline]
    fn check_blocked_ident(&mut self, node_id: NodeId) {
        if !self.check_blocked || !self.blocked.contains(node_id) {
            return;
        }
        let still_nested = match self.containers.get(&node_id).copied().flatten() {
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
        if !still_nested || self.discarded {
            self.aborted = true;
            return;
        }
        if self.in_droppable {
            self.saw_blocked_droppable = true;
        }
        if self.in_typeof {
            self.saw_blocked_typeof = true;
        }
    }

    #[inline]
    fn record_param_read(&mut self, idx: usize, node_id: NodeId) {
        self.read_counts[idx] += 1;
        let entry = (idx as u8, node_id);
        if self.reads_heap.is_empty() && *self.reads_inline_len < self.reads_inline.len() {
            self.reads_inline[*self.reads_inline_len] = entry;
            *self.reads_inline_len += 1;
        } else {
            if self.reads_heap.is_empty() {
                self.reads_heap.reserve(self.reads_inline.len() * 2);
                self.reads_heap
                    .extend_from_slice(&self.reads_inline[..*self.reads_inline_len]);
            }
            self.reads_heap.push(entry);
        }
    }

    fn check_written_identifier(&mut self, node: IdentifierReference) {
        if self.aborted {
            return;
        }
        let name_id = node.name(self.ast);
        let len = name_id.len();
        if len == 5 && matches!(self.ast.get_utf8(name_id), "await" | "yield")
            || self.own_context && len == 9 && self.ast.get_utf8(name_id) == "arguments"
        {
            self.aborted = true;
            return;
        }
        self.check_blocked_ident(node.node_id());
        if self.aborted {
            return;
        }
        if self.active != 0 && self.find_param(self.ast.get_utf8(name_id)).is_some() {
            self.aborted = true;
        }
    }

    fn visit_simple_assignment_target_write(&mut self, target: SimpleAssignmentTarget) {
        if self.aborted {
            return;
        }
        let ast = self.ast;
        match ast.simple_assignment_target_data(target) {
            SimpleAssignmentTargetData::IdentifierReference(ident) => {
                self.check_written_identifier(ident);
            }
            SimpleAssignmentTargetData::MemberExpression(member) => {
                member.object(ast).visit_with(self);
                if !self.aborted && member.computed(ast) {
                    member.property(ast).visit_with(self);
                }
            }
            SimpleAssignmentTargetData::TsAsExpression(expr) => {
                self.visit_expr_as_write(expr.expression(ast));
            }
            SimpleAssignmentTargetData::TsSatisfiesExpression(expr) => {
                self.visit_expr_as_write(expr.expression(ast));
            }
            SimpleAssignmentTargetData::TsTypeAssertion(expr) => {
                self.visit_expr_as_write(expr.expression(ast));
            }
            SimpleAssignmentTargetData::TsNonNullExpression(expr) => {
                self.visit_expr_as_write(expr.expression(ast));
            }
        }
    }

    fn visit_expr_as_write(&mut self, expr: Expr) {
        let inner = skip_parentheses(self.ast, expr);
        if let ExprData::IdentifierReference(ident) = self.ast.expr_data(inner) {
            self.check_written_identifier(ident);
        } else {
            inner.visit_with(self);
        }
    }

    fn visit_assignment_target_write(&mut self, target: AssignmentTarget) {
        if self.aborted {
            return;
        }
        match self.ast.assignment_target_data(target) {
            AssignmentTargetData::SimpleAssignmentTarget(simple) => {
                self.visit_simple_assignment_target_write(simple);
            }
            AssignmentTargetData::ArrayAssignmentTarget(array) => {
                self.visit_array_pattern_write(array);
            }
            AssignmentTargetData::ObjectAssignmentTarget(object) => {
                self.visit_object_pattern_write(object);
            }
        }
    }

    fn visit_binding_pattern_write(&mut self, pattern: BindingPattern) {
        if self.aborted {
            return;
        }
        let ast = self.ast;
        match ast.binding_pattern_data(pattern) {
            BindingPatternData::BindingIdentifier(ident) => self.visit_binding_identifier(ident),
            BindingPatternData::SimpleAssignmentTarget(simple) => {
                self.visit_simple_assignment_target_write(simple);
            }
            BindingPatternData::AssignmentPattern(assign) => {
                self.visit_binding_pattern_write(assign.left(ast));
                if !self.aborted {
                    assign.right(ast).visit_with(self);
                }
            }
            BindingPatternData::BindingRestElement(rest) => {
                self.visit_binding_pattern_write(rest.argument(ast));
            }
            BindingPatternData::ArrayPattern(array) => self.visit_array_pattern_write(array),
            BindingPatternData::ObjectPattern(object) => self.visit_object_pattern_write(object),
        }
    }

    fn visit_array_pattern_write(&mut self, array: ArrayPattern) {
        let ast = self.ast;
        for slot in array.elements(ast).iter() {
            if self.aborted {
                return;
            }
            if let Some(elem) = ast.get_node_in_sub_range(slot) {
                self.visit_binding_pattern_write(elem);
            }
        }
        if !self.aborted
            && let Some(rest) = array.rest(ast)
        {
            self.visit_binding_pattern_write(rest.argument(ast));
        }
    }

    fn visit_object_pattern_write(&mut self, object: ObjectPattern) {
        let ast = self.ast;
        for slot in object.properties(ast).iter() {
            if self.aborted {
                return;
            }
            let prop = ast.get_node_in_sub_range(slot);
            if prop.computed(ast) {
                prop.key(ast).visit_with(self);
                if self.aborted {
                    return;
                }
            }
            self.visit_binding_pattern_write(prop.value(ast));
        }
        if !self.aborted
            && let Some(rest) = object.rest(ast)
        {
            self.visit_binding_pattern_write(rest.argument(ast));
        }
    }

    fn visit_nested_function(&mut self, node: Function, mode: NestMode) {
        if self.aborted {
            return;
        }
        let ast = self.ast;
        let prev_ctx = self.own_context;
        let prev_mode = self.nest_mode;
        let prev_active = self.active;
        self.own_context = false;
        self.nest_mode = mode;
        if let Some(id) = node.id(ast) {
            self.visit_binding_identifier(id);
            self.shadow_binding_identifier(id);
        }
        self.shadow_formal_parameters(node.params(ast));
        if self.check_blocked {
            self.inner_nesting.push(node.node_id());
        }
        node.params(ast).visit_with(self);
        if !self.aborted {
            self.shadow_hoisted_in_body(node.body(ast).body(ast));
            node.body(ast).visit_with(self);
        }
        if self.check_blocked {
            self.inner_nesting.pop();
        }
        self.active = prev_active;
        self.nest_mode = prev_mode;
        self.own_context = prev_ctx;
    }

    fn visit_nested_arrow(&mut self, node: ArrowFunctionExpression, mode: NestMode) {
        if self.aborted {
            return;
        }
        let ast = self.ast;
        let prev_mode = self.nest_mode;
        let prev_active = self.active;
        self.nest_mode = mode;
        self.shadow_formal_parameters(node.params(ast));
        if self.check_blocked {
            self.inner_nesting.push(node.node_id());
        }
        node.params(ast).visit_with(self);
        if !self.aborted {
            if let ArrowFunctionBodyData::FunctionBody(body) =
                ast.arrow_function_body_data(node.body(ast))
            {
                self.shadow_hoisted_in_body(body.body(ast));
            }
            node.body(ast).visit_with(self);
        }
        if self.check_blocked {
            self.inner_nesting.pop();
        }
        self.active = prev_active;
        self.nest_mode = prev_mode;
    }
}

impl<'a> Visit<'a> for AnalyzeInline<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    #[inline]
    fn visit_stmt(&mut self, node: Stmt) {
        if self.aborted {
            return;
        }
        let ast = self.ast;
        match ast.stmt_data(node) {
            StmtData::WithStatement(_) => {
                self.aborted = true;
            }
            StmtData::BlockStatement(block) => {
                let prev_active = self.active;
                self.shadow_lexical_decls(block.body(ast));
                for slot in block.body(ast).iter() {
                    if self.aborted {
                        break;
                    }
                    ast.get_node_in_sub_range(slot).visit_with(self);
                }
                self.active = prev_active;
            }
            StmtData::SwitchStatement(sw) => {
                sw.discriminant(ast).visit_with(self);
                if self.aborted {
                    return;
                }
                let prev_active = self.active;
                if self.active != 0 {
                    for slot in sw.cases(ast).iter() {
                        let case = ast.get_node_in_sub_range(slot);
                        self.shadow_lexical_decls(case.consequent(ast));
                    }
                }
                for slot in sw.cases(ast).iter() {
                    if self.aborted {
                        break;
                    }
                    ast.get_node_in_sub_range(slot).visit_with(self);
                }
                self.active = prev_active;
            }
            StmtData::ForStatement(s) => {
                let prev_active = self.active;
                if let Some(init) = s.init(ast)
                    && let ForStatementInitData::VariableDeclaration(var) =
                        ast.for_statement_init_data(init)
                    && var.kind(ast) != VariableKind::Var
                {
                    self.shadow_var_decl(var);
                }
                node.visit_children_with(self);
                self.active = prev_active;
            }
            StmtData::ForInStatement(s) => {
                let prev_active = self.active;
                match ast.for_statement_left_data(s.left(ast)) {
                    ForStatementLeftData::VariableDeclaration(var) => {
                        if var.kind(ast) != VariableKind::Var {
                            self.shadow_var_decl(var);
                        }
                        var.visit_with(self);
                    }
                    ForStatementLeftData::AssignmentTarget(target) => {
                        self.visit_assignment_target_write(target);
                    }
                }
                if !self.aborted {
                    s.right(ast).visit_with(self);
                }
                if !self.aborted {
                    s.body(ast).visit_with(self);
                }
                self.active = prev_active;
            }
            StmtData::ForOfStatement(s) => {
                let prev_active = self.active;
                match ast.for_statement_left_data(s.left(ast)) {
                    ForStatementLeftData::VariableDeclaration(var) => {
                        if var.kind(ast) != VariableKind::Var {
                            self.shadow_var_decl(var);
                        }
                        var.visit_with(self);
                    }
                    ForStatementLeftData::AssignmentTarget(target) => {
                        self.visit_assignment_target_write(target);
                    }
                }
                if !self.aborted {
                    s.right(ast).visit_with(self);
                }
                if !self.aborted {
                    s.body(ast).visit_with(self);
                }
                self.active = prev_active;
            }
            StmtData::TryStatement(s) => {
                s.block(ast).visit_with(self);
                if !self.aborted
                    && let Some(handler) = s.handler(ast)
                {
                    let prev_active = self.active;
                    if let Some(param) = handler.param(ast) {
                        self.shadow_binding_pattern(param);
                        param.visit_with(self);
                    }
                    if !self.aborted {
                        handler.body(ast).visit_with(self);
                    }
                    self.active = prev_active;
                }
                if !self.aborted
                    && let Some(finalizer) = s.finalizer(ast)
                {
                    finalizer.visit_with(self);
                }
            }
            _ => node.visit_children_with(self),
        }
    }

    #[inline]
    fn visit_decl(&mut self, node: Decl) {
        if !self.aborted {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_binding_pattern(&mut self, node: BindingPattern) {
        if !self.aborted {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_assignment_target(&mut self, node: AssignmentTarget) {
        if !self.aborted {
            self.visit_assignment_target_write(node);
        }
    }

    #[inline]
    fn visit_property_key(&mut self, node: PropertyKey) {
        if !self.aborted {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_argument(&mut self, node: Argument) {
        if !self.aborted {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_object_property_kind(&mut self, node: ObjectPropertyKind) {
        if !self.aborted {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_formal_parameter_item(&mut self, node: FormalParameterItem) {
        if !self.aborted {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_class_element(&mut self, node: ClassElement) {
        if !self.aborted {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_function(&mut self, node: Function) {
        self.visit_nested_function(node, NestMode::Opaque);
    }

    #[inline]
    fn visit_arrow_function_expression(&mut self, node: ArrowFunctionExpression) {
        self.visit_nested_arrow(node, NestMode::Opaque);
    }

    fn visit_class(&mut self, node: Class) {
        if self.aborted {
            return;
        }
        let ast = self.ast;
        let prev_mode = self.nest_mode;
        let prev_active = self.active;
        // `ScopeKind::Class` encloses decorators, id, super_class, and body.
        self.nest_mode = NestMode::Opaque;
        for id in node.decorators(ast).iter() {
            ast.get_node_in_sub_range(id).visit_with(self);
            if self.aborted {
                self.active = prev_active;
                self.nest_mode = prev_mode;
                return;
            }
        }
        if let Some(id) = node.id(ast) {
            self.visit_binding_identifier(id);
            self.shadow_binding_identifier(id);
            if self.aborted {
                self.active = prev_active;
                self.nest_mode = prev_mode;
                return;
            }
        }
        if let Some(super_class) = node.super_class(ast) {
            super_class.visit_with(self);
            if self.aborted {
                self.active = prev_active;
                self.nest_mode = prev_mode;
                return;
            }
        }
        // Keep decorators and `super_class` outside `inner_nesting`, matching
        // `Compressor::walk_class`.
        if self.check_blocked {
            self.inner_nesting.push(node.node_id());
        }
        for id in node.body(ast).body(ast).iter() {
            if self.aborted {
                break;
            }
            match ast.class_element_data(ast.get_node_in_sub_range(id)) {
                ClassElementData::MethodDefinition(method) => {
                    for dec in method.decorators(ast).iter() {
                        ast.get_node_in_sub_range(dec).visit_with(self);
                        if self.aborted {
                            break;
                        }
                    }
                    if !self.aborted && method.computed(ast) {
                        method.key(ast).visit_with(self);
                    }
                    if !self.aborted {
                        method.value(ast).visit_with(self);
                    }
                }
                ClassElementData::PropertyDefinition(property) => {
                    for dec in property.decorators(ast).iter() {
                        ast.get_node_in_sub_range(dec).visit_with(self);
                        if self.aborted {
                            break;
                        }
                    }
                    if !self.aborted && property.computed(ast) {
                        property.key(ast).visit_with(self);
                    }
                    if !self.aborted
                        && let Some(value) = property.value(ast)
                    {
                        let prev_ctx = self.own_context;
                        self.own_context = false;
                        value.visit_with(self);
                        self.own_context = prev_ctx;
                    }
                }
                ClassElementData::StaticBlock(block) => {
                    self.visit_static_block(block);
                }
                ClassElementData::TsMethodDefinition(_) | ClassElementData::TsIndexSignature(_) => {
                }
            }
        }
        if self.check_blocked {
            self.inner_nesting.pop();
        }
        self.active = prev_active;
        self.nest_mode = prev_mode;
    }

    fn visit_static_block(&mut self, node: StaticBlock) {
        if self.aborted {
            return;
        }
        let ast = self.ast;
        let prev_ctx = self.own_context;
        let prev_mode = self.nest_mode;
        let prev_active = self.active;
        self.own_context = false;
        self.nest_mode = NestMode::Opaque;
        self.shadow_hoisted_in_body(node.body(ast));
        if self.check_blocked {
            self.inner_nesting.push(node.node_id());
        }
        for slot in node.body(ast).iter() {
            if self.aborted {
                break;
            }
            ast.get_node_in_sub_range(slot).visit_with(self);
        }
        if self.check_blocked {
            self.inner_nesting.pop();
        }
        self.active = prev_active;
        self.nest_mode = prev_mode;
        self.own_context = prev_ctx;
    }

    #[inline]
    fn visit_expr(&mut self, node: Expr) {
        if self.aborted {
            return;
        }
        let ast = self.ast;
        match ast.expr_data(node) {
            ExprData::IdentifierReference(ident) => self.visit_identifier_reference(ident),
            ExprData::NumericLiteral(_)
            | ExprData::StringLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::PrivateIdentifier(_) => {}
            ExprData::ThisExpression(e) => self.visit_this_expression(e),
            ExprData::Super(e) => self.visit_super(e),
            ExprData::MetaProperty(e) => self.visit_meta_property(e),
            ExprData::ConditionalExpression(_) | ExprData::LogicalExpression(_) => {
                let prev = self.in_droppable;
                self.in_droppable = true;
                node.visit_children_with(self);
                self.in_droppable = prev;
            }
            ExprData::SequenceExpression(sequence) => {
                let expressions = sequence.expressions(ast);
                let last = expressions.len().saturating_sub(1);
                for (index, slot) in expressions.iter().enumerate() {
                    if self.aborted {
                        break;
                    }
                    let expr = ast.get_node_in_sub_range(slot);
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
            ExprData::UnaryExpression(unary) => match unary.operator(ast) {
                UnaryOperator::Typeof => {
                    let prev = self.in_typeof;
                    self.in_typeof = true;
                    unary.argument(ast).visit_with(self);
                    self.in_typeof = prev;
                }
                UnaryOperator::Delete => {
                    let arg = unary.argument(ast);
                    if self.active != 0
                        && let ExprData::IdentifierReference(ident) =
                            ast.expr_data(skip_parentheses(ast, arg))
                        && self.find_param(ast.get_utf8(ident.name(ast))).is_some()
                    {
                        self.aborted = true;
                        return;
                    }
                    arg.visit_with(self);
                }
                _ => unary.argument(ast).visit_with(self),
            },
            ExprData::UpdateExpression(update) => {
                let clear_discarded = self.discarded && self.inner_nesting.is_empty();
                if clear_discarded {
                    self.discarded = false;
                }
                self.visit_simple_assignment_target_write(update.argument(ast));
                if clear_discarded {
                    self.discarded = true;
                }
            }
            ExprData::AssignmentExpression(assign) => {
                let clear_discarded = self.discarded && self.inner_nesting.is_empty();
                if clear_discarded {
                    self.discarded = false;
                }
                self.visit_assignment_target_write(assign.left(ast));
                if !self.aborted {
                    assign.right(ast).visit_with(self);
                }
                if clear_discarded {
                    self.discarded = true;
                }
            }
            ExprData::CallExpression(call) => {
                if crate::dynamic::direct_eval(ast, call).is_some() {
                    self.aborted = true;
                    return;
                }
                let clear_discarded = self.discarded
                    && self.inner_nesting.is_empty()
                    && super::effects::pure_arguments(ast, node).is_none()
                    && !self.pure_calls.contains(node.node_id());
                if clear_discarded {
                    self.discarded = false;
                }
                let callee = call.callee(ast);
                let callee_inner = skip_parentheses(ast, callee);
                let is_transparent = !call.optional(ast)
                    && self.nest_mode != NestMode::Opaque
                    && matches!(
                        ast.expr_data(callee_inner),
                        ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
                    )
                    && inlinable_body(ast, callee_inner).is_some();
                if is_transparent {
                    match ast.expr_data(callee_inner) {
                        ExprData::Function(f) => {
                            self.visit_nested_function(f, NestMode::Transparent);
                        }
                        ExprData::ArrowFunctionExpression(a) => {
                            self.visit_nested_arrow(a, NestMode::Transparent);
                        }
                        _ => unreachable!(),
                    }
                    if !self.aborted {
                        call.arguments(ast).visit_with(self);
                    }
                } else {
                    callee.visit_with(self);
                    if !self.aborted {
                        call.arguments(ast).visit_with(self);
                    }
                }
                if clear_discarded {
                    self.discarded = true;
                }
            }
            ExprData::NewExpression(_)
                if self.discarded
                    && self.inner_nesting.is_empty()
                    && super::effects::pure_arguments(ast, node).is_none()
                    && !self.pure_calls.contains(node.node_id()) =>
            {
                self.discarded = false;
                node.visit_children_with(self);
                self.discarded = true;
            }
            ExprData::ParenthesizedExpression(_)
            | ExprData::Function(_)
            | ExprData::ArrowFunctionExpression(_)
            | ExprData::Class(_)
            | ExprData::BinaryExpression(_)
            | ExprData::ArrayExpression(_)
            | ExprData::ObjectExpression(_)
            | ExprData::TemplateLiteral(_)
            | ExprData::NewExpression(_) => node.visit_children_with(self),
            _ if self.discarded && self.inner_nesting.is_empty() => {
                self.discarded = false;
                node.visit_children_with(self);
                self.discarded = true;
            }
            _ => node.visit_children_with(self),
        }
    }

    #[inline]
    fn visit_this_expression(&mut self, _node: ThisExpression) {
        if self.own_context {
            self.aborted = true;
        }
    }

    #[inline]
    fn visit_super(&mut self, _node: Super) {
        if self.own_context {
            self.aborted = true;
        }
    }

    #[inline]
    fn visit_meta_property(&mut self, _node: MetaProperty) {
        if self.own_context {
            self.aborted = true;
        }
    }

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        if self.aborted {
            return;
        }
        let name_id = node.name(self.ast);
        let len = name_id.len();
        if len == 5 && matches!(self.ast.get_utf8(name_id), "await" | "yield")
            || self.own_context && len == 9 && self.ast.get_utf8(name_id) == "arguments"
        {
            self.aborted = true;
            return;
        }
        let node_id = node.node_id();
        self.check_blocked_ident(node_id);
        if self.aborted {
            return;
        }
        if self.active != 0
            && let Some(idx) = self.find_param(self.ast.get_utf8(name_id))
        {
            match self.nest_mode {
                NestMode::Top => self.record_param_read(idx, node_id),
                NestMode::Transparent => {
                    if !self.param_const[idx] {
                        self.aborted = true;
                        return;
                    }
                    self.has_nested_read = true;
                    self.record_param_read(idx, node_id);
                }
                NestMode::Opaque => {
                    self.aborted = true;
                }
            }
        }
    }

    #[inline]
    fn visit_binding_identifier(&mut self, node: BindingIdentifier) {
        if !self.aborted {
            let name = node.name(self.ast);
            if name.len() == 5 && matches!(self.ast.get_utf8(name), "await" | "yield") {
                self.aborted = true;
            }
        }
    }

    #[inline]
    fn visit_jsx_element_name(&mut self, node: JsxElementName) {
        if self.aborted || self.active == 0 {
            return;
        }
        let ast = self.ast;
        let root_ident = match ast.jsx_element_name_data(node) {
            JsxElementNameData::JsxIdentifier(ident) => Some(ident),
            JsxElementNameData::JsxMemberExpression(mut member) => loop {
                match ast.jsx_member_expression_object_data(member.object(ast)) {
                    JsxMemberExpressionObjectData::JsxIdentifier(ident) => break Some(ident),
                    JsxMemberExpressionObjectData::JsxMemberExpression(inner) => member = inner,
                }
            },
            JsxElementNameData::JsxNamespacedName(_) => None,
        };
        if let Some(ident) = root_ident {
            let name = ast.get_utf8(ident.name(ast));
            if self.find_param(name).is_some() {
                self.aborted = true;
            }
        }
    }
}

/// Replacement map for `Substitute` that stays inline on the stack for the
/// common case of at most 4 parameter reads, falling back to `FxHashMap`.
enum Replacements {
    Inline {
        len: usize,
        entries: [Option<(NodeId, Expr)>; 4],
    },
    Map(FxHashMap<NodeId, Expr>),
}

impl Replacements {
    #[inline]
    fn with_capacity(cap: usize) -> Self {
        if cap <= 4 {
            Self::Inline {
                len: 0,
                entries: [None; 4],
            }
        } else {
            Self::Map(FxHashMap::with_capacity_and_hasher(cap, Default::default()))
        }
    }

    #[inline]
    fn is_empty(&self) -> bool {
        match self {
            Self::Inline { len, .. } => *len == 0,
            Self::Map(map) => map.is_empty(),
        }
    }

    #[inline]
    fn insert(&mut self, id: NodeId, expr: Expr) {
        match self {
            Self::Inline { len, entries } => {
                entries[*len] = Some((id, expr));
                *len += 1;
            }
            Self::Map(map) => {
                map.insert(id, expr);
            }
        }
    }

    #[inline]
    fn remove(&mut self, id: &NodeId) -> Option<Expr> {
        match self {
            Self::Inline { len, entries } => {
                let target = *id;
                let n = *len;
                for i in 0..n {
                    if let Some((entry_id, expr)) = entries[i]
                        && entry_id == target
                    {
                        let last = n - 1;
                        entries[i] = entries[last];
                        entries[last] = None;
                        *len = last;
                        return Some(expr);
                    }
                }
                None
            }
            Self::Map(map) => map.remove(id),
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
    replacements: Replacements,
    has_nested: bool,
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
                if self.has_nested {
                    changed |= self.walk_function(ast, function);
                }
            }
            ExprData::ArrowFunctionExpression(arrow) => {
                if self.has_nested {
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
            }
            ExprData::Class(class) => {
                if self.has_nested {
                    changed |= self.walk_class(ast, class);
                }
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
        minify_script_stable, minify_stable, minify_strict_stable, minify_with_comments, no_mangle,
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

        let out = minify_strict_stable(
            "function m(ctx){var re=/[a-z][A-Z]/;function hasWord(s){return re.test(s)}function words(s){return hasWord(s)?s.split(\" \"):[s]}return words}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(ctx){var re=/[a-z][A-Z]/;return function(s){return re.test(s)?s.split(\" \"):[s]}}"
        );

        let out = minify_strict_stable(
            "function m(){var g=/[a-z]/g;function matchAll(e){return e.match(g)||[]}return function(e){return matchAll(e)}}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var g=/[a-z]/g;return function(e){return e.match(g)||[]}}"
        );

        let out = minify_strict_stable(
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
        let out = minify_strict_stable(
            "function m(){const fn=s=>s+1;function wrap(s){return fn(s)}return s=>wrap(s)}",
            &no_arrows,
        );
        assert_eq!(
            out,
            "function m(){let fn=s=>s+1;return s=>function(s){return fn(s)}(s)}"
        );

        let out = minify_strict_stable(
            "function m(){const fn=s=>s+1;function wrap(s){return fn(s)}return function(s){return wrap(s)}}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){let fn=s=>s+1;return function(s){return(s=>fn(s))(s)}}"
        );

        let out = minify_strict_stable(
            "function m(){function target(){return 1}function get(s){return use(target,s)}return function(s){return get(s)}}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){function target(){return 1}return function(s){return use(target,s)}}"
        );

        let out = minify_strict_stable(
            "function m(){var re=/[a-z]/;function test(s){return re.test(s)}return class{static{use(test(\"b\"))}}}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=/[a-z]/;return class{static{use(re.test(\"b\"))}}}"
        );

        let out = minify_strict_stable(
            "function m(){var re=/[a-z]/;function test(s){return re.test(s)}return class{p=test(\"a\")}}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=/[a-z]/;return class{p=re.test(\"a\")}}"
        );

        let out = minify_strict_stable(
            "function m(){var re=/[a-z]/;class C extends(function(s){return re.test(s)})(\"a\"){}return 1}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=/[a-z]/;return(s=>re.test(s))(\"a\"),1}"
        );

        let out = minify_strict_stable(
            "function m(ctx=1){var re=/[a-z]/;return function(s){return(s=>re.test(s))(s)?s.split(\" \"):[s]}}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(ctx=1){var re=/[a-z]/;return function(s){return re.test(s)?s.split(\" \"):[s]}}"
        );

        let out = minify_strict_stable(
            "var re=/[a-z]/;export default function(s){return(s=>re.test(s))(s)?s.split(\" \"):[s]}",
            &top_level,
        );
        assert_eq!(
            out,
            "var re=/[a-z]/;export default function(s){return re.test(s)?s.split(\" \"):[s]}"
        );

        let out = minify_strict_stable(
            "var re=/[a-z]/;export default(s=>re.test(s))(\"a\");",
            &top_level,
        );
        assert_eq!(out, "var re=/[a-z]/;export default(s=>re.test(s))(\"a\");");

        let out = minify_strict_stable(
            "function m(){var Box=(function(){function Box(){this.a=1}Box.prototype.v=function(){};return Box})();var box=new Box();function reset(key){box=new Box(key)}var validate=function(key){if(key)reset(key);box.v()};var C=(function(){function C(){validate()}return C})();return C}",
            &opts,
        );
        assert!(out.contains("new Box(key)"));

        let out = minify_strict_stable(
            "function m(){var re=/[a-z]/;function f(flag){return flag&&re.test(\"a\")}return function(){return f(0)}}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=/[a-z]/;return function(){return(flag=>flag&&re.test(\"a\"))(0)}}"
        );

        let out = minify_strict_stable(
            "function m(x){var re=/[a-z]/;function f(a){return typeof re===\"object\"?a:x}return function(){return f(x)}}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(x){var re=/[a-z]/;return function(){return(a=>\"object\"==typeof re?a:x)(x)}}"
        );

        let out = minify_strict_stable(
            "function m(){var re=make();return(function(){return function(){return re.test(\"x\")}})()}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=make();return function(){return re.test(\"x\")}}"
        );

        let out = minify_strict_stable(
            "function m(){var re=make();return(()=>()=>re.test(\"x\"))()}",
            &opts,
        );
        assert_eq!(out, "function m(){var re=make();return()=>re.test(\"x\")}");

        let out = minify_strict_stable(
            "function m(){var re=make();return(function(){return class{p=re.test(\"x\")}})()}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=make();return class{p=re.test(\"x\")}}"
        );

        let out = minify_strict_stable(
            "function m(){var re=make();return(function(){return class{static{use(re.test(\"x\"))}}})()}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=make();return class{static{use(re.test(\"x\"))}}}"
        );

        let out = minify_strict_stable(
            "function m(){var re=make();return(function(){return class extends re.Base{}})()}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=make();return(()=>class extends re.Base{})()}"
        );

        let out = minify_strict_stable(
            "function m(){return(function(){return function(){var re=make();return(function(){return re.test(\"x\")})()}})()}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){return function(){var re=make();return(()=>re.test(\"x\"))()}}"
        );

        let out = minify_strict_stable(
            "function m(){return(function(){return class{static{var re=make();use((function(){return re.test(\"x\")})())}}})()}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){return class{static{var re=make();use((()=>re.test(\"x\"))())}}}"
        );

        let out = minify_strict_stable(
            "function m(){const fn=s=>s+1;return(function(){return()=>fn(1)})()}",
            &no_arrows,
        );
        assert_eq!(
            out,
            "function m(){let fn=s=>s+1;return function(){return()=>fn(1)}()}"
        );

        let out = minify_strict_stable(
            "function m(){var re=make();(function(){return function(){return re.test(\"x\")}})();return 1}",
            &opts,
        );
        assert_eq!(
            out,
            "function m(){var re=make();return(()=>function(){return re.test(\"x\")})(),1}"
        );
    }

    #[test]
    fn lazy_parameter_analysis_edge_cases() {
        let opts = no_mangle();

        let out = minify_stable(
            "function f(x){return(function(a){return[a,function(a){return a}]})(x)}",
            &opts,
        );
        assert_eq!(out, "function f(x){return[x,function(a){return a}]}");

        let out = minify_stable(
            "function f(x){return(function(a){return[a,function(){var a=1;return a}]})(x)}",
            &opts,
        );
        assert_eq!(out, "function f(x){return[x,function(){return 1}]}");

        let out = minify_stable(
            "function f(x){return(function(a){return[a,function(){return a}]})(x)}",
            &opts,
        );
        assert_eq!(out, "function f(x){return(a=>[a,function(){return a}])(x)}");

        let out = minify_stable(
            "function f(x){return(function(a){return[a,function(){try{g()}catch(a){return a}}]})(x)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(x){return[x,function(){try{g()}catch(a){return a}}]}"
        );

        let out = minify_stable(
            "function f(x){return(function(a){return({a}=g(),a)})(x)}",
            &opts,
        );
        assert_eq!(out, "function f(x){return(a=>({a}=g(),a))(x)}");

        let out = minify_stable("function f(x){return(function(a){return a++})(x)}", &opts);
        assert_eq!(out, "function f(x){return(a=>a++)(x)}");

        let out = minify_stable(
            "function f(x){return(function(a){return delete(a)})(x)}",
            &opts,
        );
        assert_eq!(out, "function f(x){return(a=>delete a)(x)}");

        let out = minify_stable(
            "function f(x){return(function(a){return function(){with(o)return a}})(x)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(x){return(a=>function(){with(o)return a})(x)}"
        );

        let out = minify_stable(
            "function f(x){return(function(a){return class{[a](){}}})(x)}",
            &opts,
        );
        assert_eq!(out, "function f(x){return(a=>class{[a](){}})(x)}");

        let out = minify_stable(
            "function f(x){return(function(a){return((b)=>a+b+b)(get())})(1)}",
            &opts,
        );
        assert_eq!(out, "function f(x){return(b=>1+b+b)(get())}");

        let out = minify_stable(
            "function f(x){return(function(a){return((b)=>a+b+b)(get())})(x)}",
            &opts,
        );
        assert_eq!(out, "function f(x){return(a=>(b=>a+b+b)(get()))(x)}");

        let no_iife_params = MinifierOptions {
            compress: Some(CompressOptions {
                iife_params: false,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let out = minify_stable(
            "function f(){return(function(a){return function(b=a){var a=g();return[a,a,b]}})(1)}",
            &no_iife_params,
        );
        assert_eq!(
            out,
            "function f(){return(a=>function(b=a){var a=g();return[a,a,b]})(1)}"
        );

        let out = minify_stable(
            "function f(){return(function(a){return(b=a)=>{var a=g();return[a,a,b]}})(1)}",
            &no_iife_params,
        );
        assert_eq!(
            out,
            "function f(){return(a=>(b=a)=>{var a=g();return[a,a,b]})(1)}"
        );
    }
}
