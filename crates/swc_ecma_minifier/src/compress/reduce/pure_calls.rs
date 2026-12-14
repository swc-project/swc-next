//! Calls of local functions that only create a value (`unused`).
//!
//! A call of a local function whose body only returns a value without side
//! effects, such as a closure, has the side effects of its arguments only.
//! An unused declaration that such a call initializes is removed with its
//! arguments, as the lazy initializers of bundlers such as esbuild and
//! Rolldown are.
//!
//! ```js
//! // Before
//! function f() {
//!   var lazy = (fn) => () => fn();
//!   var init = lazy(() => {
//!     payload = "large data";
//!   });
//!   var payload;
//!   return "online";
//! }
//!
//! // After
//! function f() {
//!   return "online";
//! }
//! ```

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    ArgumentData, ArrowFunctionBodyData, Ast, Expr, ExprData, FormalParameterItemData,
    FormalParameterPatternData, FormalParameters, FunctionBody, NodeId, NodeKindData, SymbolId,
};
use swc_next_ecma_semantic::{NameResolution, SymbolFlags, scope::ScopeKind};

use super::{Context, Declarations, Reduction, in_nested_code};
use crate::compress::{effects::may_have_side_effects_with, value::skip_parentheses};

impl Reduction {
    /// Collects into `pure_calls` the calls of local functions whose bodies
    /// only return values without side effects, made where the function is
    /// initialized; see `pure_callee`.
    ///
    /// The callee is a name that is declared once and never written, so
    /// each call runs the same function. The call is not optional and
    /// spreads no argument, which would run the iterator protocol.
    pub(super) fn collect_pure_calls(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        let semantic = context.semantic;
        // The end of the initialization of each pure callee, by symbol, or
        // `None` for a binding that is not a pure callee.
        let mut callees: FxHashMap<SymbolId, Option<u32>> = FxHashMap::default();
        for call in &declarations.callee_calls {
            if call.is_optional() || context.dropped_calls.contains(call.call.node_id()) {
                continue;
            }
            let Some(id) = semantic.reference_of(call.callee) else {
                continue;
            };
            let reference = semantic.reference(id);
            let NameResolution::Resolved(symbol) = reference.resolution() else {
                continue;
            };
            let Some(initialized) = *callees
                .entry(symbol)
                .or_insert_with(|| pure_callee(ast, context, declarations, symbol))
            else {
                continue;
            };
            // A function declaration is initialized when its scope is
            // entered. Code in a nested function can run before a variable
            // is initialized.
            let declared = semantic.declaration(semantic.symbol(symbol).declaration);
            if initialized != 0
                && (context.order.start(call.callee) < initialized
                    || in_nested_code(semantic, reference.scope, declared.scope))
            {
                continue;
            }
            if call.call.arguments(ast).iter().any(|id| {
                matches!(
                    ast.argument_data(ast.get_node_in_sub_range(id)),
                    ArgumentData::SpreadElement(_)
                )
            }) {
                continue;
            }
            self.pure_calls.insert(call.call.node_id());
        }
    }
}

/// The end of the initialization of `symbol`, `0` for a function
/// declaration, when it is a pure callee: a local function declaration or a
/// local variable initialized with a function expression or an arrow
/// function, declared once and never written, whose calls only return a
/// value without side effects; see `returns_pure_value`.
fn pure_callee(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    declarations: &Declarations,
    symbol: SymbolId,
) -> Option<u32> {
    let semantic = context.semantic;
    let info = semantic.symbol(symbol);
    // Code that this program cannot see, a write, or dynamic lookup can
    // replace the function.
    if !context.in_function.contains(symbol)
        || context.not_read_only.contains(symbol)
        || context.dynamic.contains(semantic, symbol)
        || info.flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
    {
        return None;
    }
    let mut iter = semantic.declarations(symbol);
    let (Some(declaration), None) = (iter.next(), iter.next()) else {
        return None;
    };
    let pure = if info.flags.contains(SymbolFlags::FUNCTION) {
        // A function in a block can also bind a name in the function scope.
        if !matches!(
            semantic.scope(declaration.scope).kind,
            ScopeKind::Function | ScopeKind::FunctionBody | ScopeKind::Global | ScopeKind::Module
        ) {
            return None;
        }
        let function = declarations.function(symbol, declaration.node)?;
        !function.r#async(ast)
            && !function.generator(ast)
            && returns_pure_value(ast, context, function.params(ast), function.body(ast))
    } else {
        let declarator = declarations.statement(symbol, declaration.node)?;
        let init = skip_parentheses(ast, declarator.init?);
        match ast.expr_data(init) {
            ExprData::Function(function) => {
                !function.r#async(ast)
                    && !function.generator(ast)
                    && returns_pure_value(ast, context, function.params(ast), function.body(ast))
            }
            ExprData::ArrowFunctionExpression(arrow) if !arrow.r#async(ast) => {
                match ast.arrow_function_body_data(arrow.body(ast)) {
                    ArrowFunctionBodyData::Expr(value) => {
                        pure_value(ast, context, arrow.params(ast), value)
                    }
                    ArrowFunctionBodyData::FunctionBody(body) => {
                        returns_pure_value(ast, context, arrow.params(ast), body)
                    }
                }
            }
            _ => false,
        }
    };
    if !pure {
        return None;
    }
    declarations.function_init_end(ast, semantic, declaration)
}

/// Whether `body` only returns a value without side effects, or nothing.
fn returns_pure_value(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    params: FormalParameters,
    body: FunctionBody,
) -> bool {
    let statements = body.body(ast);
    match statements.len() {
        0 => simple_parameters(ast, context, params).is_some(),
        1 => match ast.kind_data(statements.get_node(ast, 0).unwrap().node_id()) {
            NodeKindData::ReturnStatement(statement) => match statement.argument(ast) {
                Some(value) => pure_value(ast, context, params, value),
                None => simple_parameters(ast, context, params).is_some(),
            },
            _ => false,
        },
        _ => false,
    }
}

/// Whether evaluating `value` has no side effects, where the reads of the
/// parameters cannot throw.
fn pure_value(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    params: FormalParameters,
    value: Expr,
) -> bool {
    let Some(params) = simple_parameters(ast, context, params) else {
        return false;
    };
    let semantic = context.semantic;
    let parameter = |node: NodeId| {
        semantic.reference_of(node).is_some_and(|id| {
            matches!(semantic.reference(id).resolution(),
                NameResolution::Resolved(symbol) if params.contains(&symbol))
        })
    };
    !may_have_side_effects_with(ast, value, &parameter)
}

/// The symbols of `params` when each is a name without a default, which
/// binding the arguments cannot run code for.
fn simple_parameters(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    params: FormalParameters,
) -> Option<Vec<SymbolId>> {
    if params.rest(ast).is_some() {
        return None;
    }
    params
        .items(ast)
        .iter()
        .map(
            |id| match ast.formal_parameter_item_data(ast.get_node_in_sub_range(id)) {
                FormalParameterItemData::FormalParameter(parameter)
                    if parameter.initializer(ast).is_none()
                        && parameter.decorators(ast).is_empty() =>
                {
                    match ast.formal_parameter_pattern_data(parameter.pattern(ast)) {
                        FormalParameterPatternData::BindingIdentifier(binding) => {
                            context.semantic.symbol_of(binding.node_id())
                        }
                        _ => None,
                    }
                }
                _ => None,
            },
        )
        .collect()
}
