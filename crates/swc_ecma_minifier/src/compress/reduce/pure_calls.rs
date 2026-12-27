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

use swc_next_ecma_ast::{
    ArrowFunctionBodyData, Ast, CallExpression, Expr, ExprData, FormalParameterItemData,
    FormalParameterPatternData, FormalParameters, FunctionBody, NodeId, NodeKind, NodeKindData,
    SymbolId,
};
use swc_next_ecma_semantic::{SymbolFlags, scope::ScopeKind};

use super::{Context, Declarations, Reduction, in_nested_code};
use crate::{
    compress::{
        builtins::is_object_literal, effects::may_have_side_effects_with, value::skip_parentheses,
    },
    node_flags::NodeFlags,
};

/// Cache sentinel indicating `pure_callee` has not been computed for a symbol.
const PURE_CALLEE_UNKNOWN: u32 = u32::MAX;

/// Cache sentinel indicating a symbol is not a pure callee.
const PURE_CALLEE_NONE: u32 = u32::MAX - 1;

impl Reduction {
    /// Whether `call` invokes a local function whose body only returns a value
    /// without side effects, at a point where the function is initialized; see
    /// `pure_callee`.
    ///
    /// The callee is a name that is declared once and never written, so each
    /// call runs the same function. The call is not optional; argument side
    /// effects and spreads are checked by `may_have_side_effects_with_calls`.
    pub(super) fn is_pure_call(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        call: CallExpression,
    ) -> bool {
        if call.optional(ast) || context.dropped_calls.contains(call.node_id()) {
            return false;
        }
        let callee = skip_parentheses(ast, call.callee(ast));
        let callee_id = callee.node_id();
        if ast.node_kind(callee_id) != NodeKind::IdentifierReference {
            return false;
        }
        let semantic = context.semantic;
        let Some(id) = semantic.reference_of(callee_id) else {
            return false;
        };
        let reference = semantic.reference(id);
        let Some(symbol) = reference.symbol else {
            return false;
        };
        if !context.in_function.contains(symbol)
            || context.not_read_only.contains(symbol)
            || !declarations.is_pure_callee_candidate(symbol)
        {
            return false;
        }
        let idx = symbol.index();
        let cached = self
            .pure_callees
            .borrow()
            .get(idx)
            .copied()
            .unwrap_or(PURE_CALLEE_UNKNOWN);
        let encoded = if cached != PURE_CALLEE_UNKNOWN {
            cached
        } else {
            let encoded = match pure_callee(ast, context, declarations, symbol) {
                Some(end) => {
                    debug_assert!(end < PURE_CALLEE_NONE);
                    end
                }
                None => PURE_CALLEE_NONE,
            };
            let mut cache = self.pure_callees.borrow_mut();
            if cache.is_empty() {
                cache.resize(semantic.symbol_count().max(idx + 1), PURE_CALLEE_UNKNOWN);
            } else if idx >= cache.len() {
                cache.resize(idx + 1, PURE_CALLEE_UNKNOWN);
            }
            cache[idx] = encoded;
            encoded
        };
        if encoded == PURE_CALLEE_NONE {
            return false;
        }
        let initialized = encoded;
        // A function declaration is initialized when its scope is entered. Code
        // in a nested function can run before a variable is initialized.
        if initialized != 0 {
            let declared = semantic.declaration(semantic.symbol_declaration(symbol));
            if context.order.start(callee_id) < initialized
                || in_nested_code(semantic, reference.scope, declared.scope)
            {
                return false;
            }
        }
        true
    }
}

/// Whether `node` reads a local binding that holds the object or array literal
/// of its initializer: the binding is declared once and never written, and the
/// read runs after the initialization. Code can have changed the properties of
/// the object.
pub(super) fn reads_object_literal(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    declarations: &Declarations,
    node: NodeId,
) -> bool {
    let semantic = context.semantic;
    let Some(id) = semantic.reference_of(node) else {
        return false;
    };
    let reference = semantic.reference(id);
    let Some(symbol) = reference.symbol else {
        return false;
    };
    if !context.in_function.contains(symbol) || context.not_read_only.contains(symbol) {
        return false;
    }
    let declaration = semantic.declaration(semantic.symbol_declaration(symbol));
    let Some(declarator) = declarations.statement(symbol, declaration.node) else {
        return false;
    };
    declarator
        .init
        .is_some_and(|init| is_object_literal(ast, skip_parentheses(ast, init)))
        && declarations
            .init_end(ast, semantic, declaration, declarator)
            .is_some_and(|end| context.order.start(node) >= end)
        && !in_nested_code(semantic, reference.scope, declaration.scope)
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
    let flags = semantic.symbol_flags(symbol);
    // Dynamic lookup or Annex B block-function hoisting can replace the
    // function.
    if (!context.dynamic.is_empty() && context.dynamic.contains(semantic, symbol))
        || flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION)
    {
        return None;
    }
    let mut iter = semantic.declarations(symbol);
    let (Some(declaration), None) = (iter.next(), iter.next()) else {
        return None;
    };
    let pure = if flags.contains(SymbolFlags::FUNCTION) {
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
        0 => has_simple_parameters(ast, context.flags, params),
        1 => match ast.kind_data(statements.get_node(ast, 0).unwrap().node_id()) {
            NodeKindData::ReturnStatement(statement) => match statement.argument(ast) {
                Some(value) => pure_value(ast, context, params, value),
                None => has_simple_parameters(ast, context.flags, params),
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
    if !has_simple_parameters(ast, context.flags, params) {
        return false;
    }
    let semantic = context.semantic;
    let items = params.items(ast);
    let parameter = |node: NodeId| {
        if items.is_empty() || ast.node_kind(node) != NodeKind::IdentifierReference {
            return false;
        }
        let Some(id) = semantic.reference_of(node) else {
            return false;
        };
        let Some(symbol) = semantic.reference(id).symbol else {
            return false;
        };
        items.iter().any(|item_id| {
            let FormalParameterItemData::FormalParameter(parameter) =
                ast.formal_parameter_item_data(ast.get_node_in_sub_range(item_id))
            else {
                return false;
            };
            let FormalParameterPatternData::BindingIdentifier(binding) =
                ast.formal_parameter_pattern_data(parameter.pattern(ast))
            else {
                return false;
            };
            semantic.symbol_of(binding.node_id()) == Some(symbol)
        })
    };
    !may_have_side_effects_with(ast, value, &parameter)
}

/// Whether `params` has only plain binding-identifier parameters without rest,
/// defaults, or decorators, so binding arguments cannot run code.
#[inline]
fn has_simple_parameters(ast: &Ast<'_>, flags: &NodeFlags, params: FormalParameters) -> bool {
    params.rest(ast).is_none() && !flags.is_complex_params(params.node_id())
}
