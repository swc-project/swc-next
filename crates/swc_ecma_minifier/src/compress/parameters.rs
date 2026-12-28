//! Drops unused or unpassed function parameters (`iife_params`,
//! `keep_fargs: false`) and unused pure call arguments (`side_effects`).
//!
//! For IIFEs, unused trailing and middle parameters and unpassed parameters
//! (replacing reads with `void 0` when shorter) are removed. Other functions
//! keep their parameters unless `keep_fargs` is disabled.
//!
//! ```js
//! // Before
//! (function (a, unused, undef) { return a === undef; })(x);
//!
//! // After
//! (function (a) { return a === void 0; })(x);
//! ```

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    ArgumentData, ArrowFunctionBodyData, ArrowFunctionExpression, Ast, BindingPatternData,
    CallExpression, Expr, ExprData, FormalParameterItemData, FormalParameterKind,
    FormalParameterPatternData, FormalParameters, FunctionBody, FunctionType, IdentifierReference,
    JsxIdentifier, NodeId, NodeKind, NodeKindData, ObjectProperty, SymbolId, Visit, VisitWith,
};
use swc_next_ecma_semantic::{ReferenceId, Semantic};

use super::{
    order::{Extent, TreeOrder},
    reduce::{self, Constant},
    value::{has_spread, skip_parentheses},
};
use crate::{CompressOptions, dynamic::DynamicScopes, id_set::IdSet};

/// The parameters that a function keeps: the number of trailing items kept,
/// whether it keeps its rest parameter, and a bitmask of unused middle
/// parameters (`index < 64 && index < items`) removed from an IIFE along with
/// their pure arguments.
#[derive(Clone, Copy)]
pub(super) struct Kept {
    items: usize,
    rest: bool,
    dropped_mask: u64,
}

/// The call arguments that a call keeps: trailing arguments at indices `>= len`
/// are dropped, and arguments whose bit `i < 64` is set in `dropped_mask` are
/// removed.
#[derive(Clone, Copy)]
pub(super) struct TrimmedArgs {
    pub(super) len: usize,
    pub(super) dropped_mask: u64,
}

/// Removes the parameters that `kept` drops from a parameter list.
pub(super) fn trim(ast: &mut Ast<'_>, params: FormalParameters, kept: Kept) {
    let mut items = params.items(ast);
    let mut changed = false;
    if kept.items < items.len() {
        items.split_off(kept.items);
        changed = true;
    }
    if kept.dropped_mask != 0 {
        let filtered: Vec<_> = items
            .iter()
            .enumerate()
            .filter(|&(index, _)| index >= 64 || kept.dropped_mask & (1 << index) == 0)
            .map(|(_, id)| ast.get_node_in_sub_range(id))
            .collect();
        items = ast.add_sub_range(filtered);
        changed = true;
    }
    if changed {
        params.set_items(ast, items);
    }
    if !kept.rest {
        params.set_rest(ast, None);
    }
}

/// Removes the arguments that `trimmed` drops from a call expression.
pub(super) fn trim_args(ast: &mut Ast<'_>, call: CallExpression, trimmed: TrimmedArgs) {
    let mut arguments = call.arguments(ast);
    let mut changed = false;
    if trimmed.len < arguments.len() {
        arguments.split_off(trimmed.len);
        changed = true;
    }
    if trimmed.dropped_mask != 0 {
        let filtered: Vec<_> = arguments
            .iter()
            .enumerate()
            .filter(|&(index, _)| index >= 64 || trimmed.dropped_mask & (1 << index) == 0)
            .map(|(_, id)| ast.get_node_in_sub_range(id))
            .collect();
        arguments = ast.add_sub_range(filtered);
        changed = true;
    }
    if changed {
        call.set_arguments(ast, arguments);
    }
}

/// No parameter: a function without a rest parameter or a function
/// expression without a name.
const NO_PARAM: u32 = u32::MAX;
/// A parameter that is not a single name with a symbol and without a default,
/// or whose value a body `var` of the same name can read.
const OPAQUE_PARAM: u32 = u32::MAX - 1;

/// The symbol of a binding in the encoding of `ParamList`. `body` is the body
/// of the function, if it has one.
///
/// In a function with parameter expressions, a body `var` with the name of a
/// parameter is a separate, linked symbol that starts with the value of the
/// parameter. The parameter value is then used although the parameter symbol
/// has no reads, so the parameter is opaque, unless the body gives the `var`
/// a new value before any read (see `overwritten_first`).
fn param_symbol(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    body: Option<FunctionBody>,
    binding: NodeId,
) -> u32 {
    let Some(symbol) = semantic.symbol_of(binding) else {
        return OPAQUE_PARAM;
    };
    // The linked symbols start with `symbol`.
    let mut linked = semantic.linked_symbols(symbol).skip(1);
    match (linked.next(), linked.next()) {
        (None, _) => symbol.index() as u32,
        (Some(var), None)
            if body.is_some_and(|body| overwritten_first(ast, semantic, body, var)) =>
        {
            symbol.index() as u32
        }
        _ => OPAQUE_PARAM,
    }
}

/// Whether `body` gives its `var` symbol `var` a new value before code can
/// read the value that it takes from its parameter, as in
/// `function (a, c = 1) { var a = 5; return a + c; }`: a `var` statement of
/// `body` initializes it, and no code before the initializer refers to it.
/// The statements of `body` run in order. A function can run before the
/// initializer through hoisting, so a read in a nested function keeps the
/// value.
#[cold]
#[inline(never)]
fn overwritten_first(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    body: FunctionBody,
    var: SymbolId,
) -> bool {
    let scope = semantic.scope_of_symbol(var);
    if semantic
        .uses(var)
        .iter()
        .any(|&id| semantic.scope_hoist_target(semantic.reference(id).scope) != scope)
    {
        return false;
    }
    let mut refers = Refers {
        ast,
        semantic,
        symbol: var,
        found: false,
    };
    for id in body.body(ast).iter() {
        let statement = ast.get_node_in_sub_range(id);
        let NodeKindData::VariableDeclaration(declaration) = ast.kind_data(statement.node_id())
        else {
            statement.visit_with(&mut refers);
            if refers.found {
                return false;
            }
            continue;
        };
        for id in declaration.declarators(ast).iter() {
            let declarator = ast.get_node_in_sub_range(id);
            if let BindingPatternData::BindingIdentifier(binding) =
                ast.binding_pattern_data(declarator.id(ast))
                && semantic.symbol_of(binding.node_id()) == Some(var)
                && let Some(init) = declarator.init(ast)
            {
                init.visit_with(&mut refers);
                return !refers.found;
            }
            declarator.visit_with(&mut refers);
            if refers.found {
                return false;
            }
        }
    }
    false
}

/// Finds a reference to `symbol`.
struct Refers<'a, 'b> {
    ast: &'b Ast<'a>,
    semantic: &'b Semantic<'a>,
    symbol: SymbolId,
    found: bool,
}

impl<'a> Visit<'a> for Refers<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn visit_identifier_reference(&mut self, reference: IdentifierReference) {
        self.found |= self
            .semantic
            .reference_of(reference.node_id())
            .is_some_and(|id| self.semantic.reference(id).symbol == Some(self.symbol));
    }

    fn visit_jsx_identifier(&mut self, reference: JsxIdentifier) {
        self.found |= self
            .semantic
            .reference_of(reference.node_id())
            .is_some_and(|id| self.semantic.reference(id).symbol == Some(self.symbol));
    }
}

/// The symbols of the parameters of a function, read once so that later
/// decisions about its parameters and arguments read no nodes. The symbols
/// are in a list that many functions share.
#[derive(Clone, Copy)]
pub(super) struct ParamList {
    /// Where the parameters start in the shared list.
    start: u32,
    /// The number of parameters, without the rest parameter.
    len: u32,
    /// The rest parameter, or `NO_PARAM`.
    rest: u32,
}

impl ParamList {
    /// Appends the parameters of `params` to `symbols`. `body` is the body of
    /// the function, if it has one.
    pub(super) fn read(
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        params: FormalParameters,
        body: Option<FunctionBody>,
        symbols: &mut Vec<u32>,
    ) -> Self {
        let start = symbols.len() as u32;
        let items = params.items(ast);
        for id in items.iter() {
            let item = ast.get_node_in_sub_range(id);
            let symbol = match ast.formal_parameter_item_data(item) {
                FormalParameterItemData::FormalParameter(parameter)
                    if parameter.initializer(ast).is_none() =>
                {
                    match ast.formal_parameter_pattern_data(parameter.pattern(ast)) {
                        FormalParameterPatternData::BindingIdentifier(binding) => {
                            param_symbol(ast, semantic, body, binding.node_id())
                        }
                        _ => OPAQUE_PARAM,
                    }
                }
                _ => OPAQUE_PARAM,
            };
            symbols.push(symbol);
        }
        let rest = match params.rest(ast) {
            Some(rest) => match ast.formal_parameter_pattern_data(rest.argument(ast)) {
                FormalParameterPatternData::BindingIdentifier(binding) => {
                    param_symbol(ast, semantic, body, binding.node_id())
                }
                _ => OPAQUE_PARAM,
            },
            None => NO_PARAM,
        };
        Self {
            start,
            len: items.len() as u32,
            rest,
        }
    }

    /// The encoded parameter symbols of this list in `symbols`.
    #[inline]
    pub(super) fn items_slice(self, symbols: &[u32]) -> &[u32] {
        let start = self.start as usize;
        &symbols[start..start + self.len as usize]
    }

    /// Whether every parameter in this list is a single binding identifier
    /// without a default initializer or rest parameter.
    #[inline]
    pub(super) fn all_simple(self, symbols: &[u32]) -> bool {
        !self.has_rest() && !self.items_slice(symbols).contains(&OPAQUE_PARAM)
    }

    /// The index of `symbol` among simple parameters, if present.
    #[inline]
    pub(super) fn position_of(self, symbols: &[u32], symbol: SymbolId) -> Option<usize> {
        let raw = symbol.index() as u32;
        self.items_slice(symbols).iter().position(|&s| s == raw)
    }

    /// The number of parameters, without the rest parameter.
    pub(super) fn len(self) -> usize {
        self.len as usize
    }

    pub(super) fn has_rest(self) -> bool {
        self.rest != NO_PARAM
    }

    /// The symbol of the parameter at `index`, or `None` when it is not a
    /// single name without a default.
    fn item(self, symbols: &[u32], index: usize) -> Option<SymbolId> {
        let symbol = symbols[self.start as usize + index];
        (symbol != OPAQUE_PARAM).then(|| SymbolId::from_usize(symbol as usize))
    }

    /// The symbol of the rest parameter when it is a single name. The outer
    /// `None` means that the function has no rest parameter.
    pub(super) fn rest(self) -> Option<Option<SymbolId>> {
        match self.rest {
            NO_PARAM => None,
            OPAQUE_PARAM => Some(None),
            symbol => Some(Some(SymbolId::from_usize(symbol as usize))),
        }
    }

    /// The number of the first `len` parameters that remain when the trailing
    /// ones that `is_unused` accepts are dropped.
    pub(super) fn needed(
        self,
        symbols: &[u32],
        len: usize,
        is_unused: impl Fn(SymbolId) -> bool,
    ) -> usize {
        let start = self.start as usize;
        symbols[start..start + len]
            .iter()
            .rposition(|&symbol| {
                symbol == OPAQUE_PARAM || !is_unused(SymbolId::from_usize(symbol as usize))
            })
            .map_or(0, |index| index + 1)
    }

    /// The fewest leading arguments a call to the function may need
    /// (excluding `arguments` usage, which the caller checks). Returns `None`
    /// when a used or non-identifier rest parameter can observe any number of
    /// arguments. `is_unused` rejects a parameter that has uses or that
    /// dynamic lookup can see.
    pub(super) fn max_needed_args(
        self,
        symbols: &[u32],
        is_unused: impl Fn(SymbolId) -> bool,
    ) -> Option<usize> {
        match self.rest() {
            None => {}
            Some(Some(rest)) if is_unused(rest) => {}
            Some(_) => return None,
        }
        Some(self.needed(symbols, self.len(), is_unused))
    }
}

/// The body of `arrow` when it is a block.
fn arrow_body(ast: &Ast<'_>, arrow: ArrowFunctionExpression) -> Option<FunctionBody> {
    match ast.arrow_function_body_data(arrow.body(ast)) {
        ArrowFunctionBodyData::FunctionBody(body) => Some(body),
        ArrowFunctionBodyData::Expr(_) => None,
    }
}

/// A call of a function expression or of an arrow function, with what
/// `trailing_parameters` and argument trimming read of the call and of the
/// function.
#[derive(Clone, Copy)]
pub(super) struct Iife {
    pub(super) call: CallExpression,
    /// The called function.
    pub(super) function: NodeId,
    pub(super) list: ParamList,
    /// The name of a function expression, `NO_PARAM` without a name.
    name: u32,
    /// The number of arguments.
    pub(super) arguments: u32,
    pub(super) arrow: bool,
    /// Whether an argument is a spread element, or `None` when the arguments
    /// are not read yet.
    spread: Option<bool>,
}

impl Iife {
    /// A call of the function declaration `function` with the parameters
    /// `list`, which moves to the call.
    pub(super) fn moved(
        call: CallExpression,
        function: NodeId,
        list: ParamList,
        arguments: u32,
        recursive: bool,
    ) -> Self {
        Self {
            call,
            function,
            list,
            name: if recursive { OPAQUE_PARAM } else { NO_PARAM },
            arguments,
            arrow: false,
            spread: None,
        }
    }

    /// Marks this moved call as invoking a recursive function expression whose
    /// own name can be called with different argument lists.
    pub(super) fn mark_recursive(&mut self) {
        self.name = OPAQUE_PARAM;
    }

    /// Whether an argument is a spread element, which can pass any number of
    /// arguments.
    fn has_spread(&mut self, ast: &Ast<'_>) -> bool {
        let call = self.call;
        *self
            .spread
            .get_or_insert_with(|| has_spread(ast, call.arguments(ast)))
    }

    /// Reads `call`, whose callee without parentheses is `callee`. Returns
    /// `None` when the callee is not a function.
    pub(super) fn read(
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        call: CallExpression,
        callee: Expr,
        symbols: &mut Vec<u32>,
    ) -> Option<Self> {
        let (params, body, name, arrow) = match ast.expr_data(callee) {
            ExprData::Function(function) => (
                function.params(ast),
                Some(function.body(ast)),
                function
                    .id(ast)
                    .filter(|_| function.function_type(ast) != FunctionType::FunctionDeclaration)
                    .map_or(NO_PARAM, |name| {
                        param_symbol(ast, semantic, None, name.node_id())
                    }),
                false,
            ),
            ExprData::ArrowFunctionExpression(arrow) => {
                (arrow.params(ast), arrow_body(ast, arrow), NO_PARAM, true)
            }
            _ => return None,
        };
        Some(Self {
            call,
            function: callee.node_id(),
            list: ParamList::read(ast, semantic, params, body, symbols),
            name,
            arguments: call.arguments(ast).len() as u32,
            arrow,
            spread: None,
        })
    }
}

/// Outputs updated when `trailing_parameters` replaces unpassed parameter reads
/// with `undefined`.
pub(super) struct InlinedOutput<'a> {
    pub(super) values: &'a mut FxHashMap<NodeId, Constant>,
    pub(super) nodes: &'a mut IdSet<NodeId>,
    /// The nodes added to `nodes`, in order.
    pub(super) order: &'a mut Vec<NodeId>,
    pub(super) recheck_extents: Option<&'a mut Vec<Extent>>,
}

/// The calls that `trailing_parameters` decides.
#[derive(Clone, Copy)]
pub(super) struct Calls<'a> {
    /// The calls of function expressions that the tree walk of
    /// `Declarations::scan` found.
    pub(super) iife: &'a [Iife],
    /// The calls that function declarations move to, whose parameters live in
    /// `symbols`.
    pub(super) moved_declared: &'a [Iife],
    /// The list that holds the parameters of `iife` and `moved_declared`.
    pub(super) symbols: &'a [u32],
    /// The calls that function expressions or arrows move to.
    pub(super) moved: &'a [Iife],
    /// The list that holds the parameters of `moved`.
    pub(super) moved_symbols: &'a [u32],
    /// When true, skip the full-arena function scan even if `keep_fargs` is
    /// false (used in the preliminary loop that only needs IIFE trimming).
    pub(super) iife_only: bool,
}

/// Decides the parameters that each function keeps, by function node, and
/// returns the removed `(function, symbol)` parameters whose reads hold
/// `undefined`. A parameter that `is_used` rejects is unused: its reads are in
/// code that the traversal removes.
///
/// `calls` is `None` when no tree walk ran. With `keep_fargs`, only these
/// calls are decided. Otherwise, or without the calls, the arena is scanned
/// here for all functions and calls. A function declaration loses its name
/// when it moves to a call.
#[expect(clippy::too_many_arguments)]
pub(super) fn trailing_parameters(
    ast: &Ast<'_>,
    calls: Option<Calls<'_>>,
    context: &reduce::Context<'_, '_>,
    is_used: &dyn Fn(SymbolId) -> bool,
    is_pure_expr: &dyn Fn(Expr) -> bool,
    trimmed_args: &mut FxHashMap<NodeId, TrimmedArgs>,
    dropped_args: &mut Vec<Expr>,
    shorthand_values: &mut Option<IdSet<NodeId>>,
) -> (FxHashMap<NodeId, Kept>, Vec<(NodeId, SymbolId)>) {
    let options = context.options;
    if !options.iife_params && options.keep_fargs {
        return (FxHashMap::default(), Vec::new());
    }
    let mut context = Context {
        ast,
        semantic: context.semantic,
        dynamic: context.dynamic,
        options,
        name_length: context.name_length,
        own_arguments: context.own_arguments,
        order: context.order,
        is_used,
        is_pure_expr,
        shorthand_values,
        undefined: Vec::new(),
        decisions: FxHashMap::default(),
        trimmed_args,
        dropped_args,
        symbols: Vec::new(),
    };
    let functions = [NodeKind::Function, NodeKind::ArrowFunctionExpression];
    match calls {
        Some(calls) => {
            if !options.keep_fargs && !calls.iife_only {
                // Visit functions first, then IIFE and moved calls.
                context.visit_kinds(functions);
            }
            // Calls are visited after functions, so the decision of a call
            // replaces a decision made without the call.
            for &iife in calls.iife {
                context.call(iife, calls.symbols);
            }
            for &iife in calls.moved_declared {
                context.call(iife, calls.symbols);
            }
            for &iife in calls.moved {
                context.call(iife, calls.moved_symbols);
            }
        }
        None => {
            // A moved function can follow its call in the arena.
            context.visit_kinds(functions);
            context.visit_kinds([NodeKind::CallExpression; 2]);
        }
    }
    (context.decisions, context.undefined)
}

/// Applies removed unpassed parameters returned by `trailing_parameters` to `inlined`.
pub(super) fn apply_undefined(
    context: &reduce::Context<'_, '_>,
    undefined: Vec<(NodeId, SymbolId)>,
    inlined: &mut InlinedOutput<'_>,
) {
    for (function, symbol) in undefined {
        let mut added = false;
        for id in context.semantic.uses(symbol) {
            let node = context.semantic.reference(*id).node;
            inlined.values.insert(node, Constant::Undefined);
            if inlined.nodes.insert(node) {
                inlined.order.push(node);
                added = true;
            }
        }
        if added && let Some(extents) = inlined.recheck_extents.as_deref_mut() {
            let extent = context.order.extent(function);
            if extents.last() != Some(&extent) {
                extents.push(extent);
            }
        }
    }
}

struct Context<'s, 'a> {
    ast: &'s Ast<'a>,
    semantic: &'s Semantic<'a>,
    dynamic: &'s DynamicScopes,
    options: &'s CompressOptions,
    /// The printed length of each binding's name.
    name_length: &'s dyn Fn(&Ast<'_>, NodeId) -> usize,
    /// Functions whose own `arguments` object is referenced.
    own_arguments: &'s IdSet<NodeId>,
    order: &'s TreeOrder,
    /// Whether a symbol has uses outside removed code.
    is_used: &'s dyn Fn(SymbolId) -> bool,
    /// Whether an expression is side-effect-free and safe to drop.
    is_pure_expr: &'s dyn Fn(Expr) -> bool,
    /// The values of shorthand properties, collected when first needed.
    shorthand_values: &'s mut Option<IdSet<NodeId>>,
    /// Removed parameters whose reads are `undefined`, with their function node.
    undefined: Vec<(NodeId, SymbolId)>,
    /// The parameters that each function keeps, by function node.
    decisions: FxHashMap<NodeId, Kept>,
    trimmed_args: &'s mut FxHashMap<NodeId, TrimmedArgs>,
    dropped_args: &'s mut Vec<Expr>,
    /// The parameters of the function that `visit` decides.
    symbols: Vec<u32>,
}

impl Context<'_, '_> {
    /// Visits the nodes of the arena that have one of `kinds`.
    fn visit_kinds(&mut self, kinds: [NodeKind; 2]) {
        let ast = self.ast;
        for (index, &kind) in ast.node_kinds().raw.iter().enumerate() {
            if kinds.contains(&kind) {
                self.visit(NodeId::from_usize(index));
            }
        }
    }

    /// Decides a function, or the function that a call calls.
    fn visit(&mut self, node: NodeId) {
        let ast = self.ast;
        let mut symbols = std::mem::take(&mut self.symbols);
        symbols.clear();
        match ast.kind_data(node) {
            NodeKindData::CallExpression(call) => {
                let callee = skip_parentheses(ast, call.callee(ast));
                if let Some(iife) = Iife::read(ast, self.semantic, call, callee, &mut symbols) {
                    self.call(iife, &symbols);
                }
            }
            NodeKindData::Function(function) if !self.options.keep_fargs => {
                let body = Some(function.body(ast));
                self.function(node, function.params(ast), body, &mut symbols);
            }
            NodeKindData::ArrowFunctionExpression(arrow) if !self.options.keep_fargs => {
                self.function(
                    node,
                    arrow.params(ast),
                    arrow_body(ast, arrow),
                    &mut symbols,
                );
            }
            _ => {}
        }
        self.symbols = symbols;
    }

    /// Decides a function without a call.
    fn function(
        &mut self,
        function: NodeId,
        params: FormalParameters,
        body: Option<FunctionBody>,
        symbols: &mut Vec<u32>,
    ) {
        // A setter needs its parameter, and a method can be exposed.
        if params.kind(self.ast) == FormalParameterKind::UniqueFormalParameters {
            return;
        }
        let list = ParamList::read(self.ast, self.semantic, params, body, symbols);
        if let Some((kept, _)) = self.decide(function, list, symbols, None) {
            self.decisions.insert(function, kept);
        }
    }

    /// Decides the function that `iife` calls, whose parameters are in
    /// `symbols`.
    fn call(&mut self, iife: Iife, symbols: &[u32]) {
        if iife.list.len() == 0 && !iife.list.has_rest() {
            return;
        }
        if let Some((kept, arg_mask)) = self.decide(iife.function, iife.list, symbols, Some(iife)) {
            self.decisions.insert(iife.function, kept);
            if arg_mask != 0 {
                self.trimmed_args
                    .entry(iife.call.node_id())
                    .and_modify(|existing| existing.dropped_mask |= arg_mask)
                    .or_insert(TrimmedArgs {
                        len: iife.arguments as usize,
                        dropped_mask: arg_mask,
                    });
            }
        }
    }

    /// Decides the parameters that a function keeps, along with a bitmask of
    /// removed IIFE call arguments. `list` holds the parameters, in `symbols`.
    /// `call` is the call of an invoked function. Returns `None` when every
    /// parameter is kept.
    fn decide(
        &mut self,
        function: NodeId,
        list: ParamList,
        symbols: &[u32],
        call: Option<Iife>,
    ) -> Option<(Kept, u64)> {
        let ast = self.ast;
        let semantic = self.semantic;
        // The call when `iife_params` can use its arguments.
        let (remove_unused, mut iife_call) = match call {
            Some(iife) => {
                let name = iife.name;
                // The name can expose the function.
                if name != NO_PARAM
                    && (name == OPAQUE_PARAM
                        || !semantic
                            .uses(SymbolId::from_usize(name as usize))
                            .is_empty())
                {
                    return None;
                }
                let iife_params = self.options.iife_params;
                (
                    iife_params || !self.options.keep_fargs,
                    iife_params.then_some(iife),
                )
            }
            None => (true, None),
        };
        // `arguments.callee.length` and `arguments[i]` observe parameters.
        let is_arrow = match call {
            Some(iife) => iife.arrow,
            None => ast.node_kind(function) != NodeKind::Function,
        };
        if !is_arrow && self.own_arguments.contains(function) {
            return None;
        }
        // Without dynamic lookup, no scope is visible to it. Because
        // `DynamicScopes::visible` is upward-closed, a non-visible function
        // scope implies none of its parameter scopes are visible either.
        let check_dynamic = !self.dynamic.is_empty()
            && match semantic.scope_of(function) {
                Some(scope) => {
                    if self.dynamic.is_visible(scope) {
                        return None;
                    }
                    false
                }
                None => true,
            };
        let undefined_start = self.undefined.len();
        let mut kept = Kept {
            items: list.len(),
            rest: list.has_rest(),
            dropped_mask: 0,
        };
        if let Some(rest) = list.rest()
            && let Some(symbol) = self.visible(rest, check_dynamic)
            && remove_unused
            && !(self.is_used)(symbol)
        {
            kept.rest = false;
        }
        // Trailing parameters can only be dropped without their arguments when
        // no rest parameter remains to collect shifted arguments.
        if !kept.rest {
            while kept.items > 0 {
                let index = kept.items - 1;
                let Some(symbol) = self.visible(list.item(symbols, index), check_dynamic) else {
                    break;
                };
                if remove_unused && !(self.is_used)(symbol) {
                    kept.items = index;
                    continue;
                }
                // Without an argument, a parameter that nothing assigns or
                // redeclares holds `undefined`. Its reads become `void 0`, and
                // the name and a comma are removed from the list. A read in the
                // default of an earlier parameter throws instead. A spread
                // argument can pass any number of arguments.
                if !iife_call
                    .as_mut()
                    .is_some_and(|iife| index >= iife.arguments as usize && !iife.has_spread(ast))
                {
                    break;
                }
                let uses = semantic.uses(symbol);
                if uses.is_empty() {
                    break;
                }
                let Some((params, binding)) = binding(ast, function, index) else {
                    break;
                };
                let name = (self.name_length)(ast, binding);
                let mut declarations = semantic.declarations(symbol);
                if uses.len() * "void 0".len() <= uses.len() * name + name + 1
                    && declarations.next().is_some()
                    && declarations.next().is_none()
                    && uses.iter().all(|id| {
                        let reference = semantic.reference(*id);
                        reference.flags.is_read_only()
                            && reference.symbol == Some(symbol)
                            && !self
                                .order
                                .extent(params.node_id())
                                .contains(self.order.extent(reference.node))
                    })
                    && (uses.len() * ("void 0".len() + 1) <= name + 1
                        || uses.len() * "void 0".len()
                            + self.shorthand_cost(function, binding, name, uses)
                            <= uses.len() * name + name + 1)
                {
                    self.undefined.push((function, symbol));
                    kept.items = index;
                    continue;
                }
                break;
            }
        }
        // Remove unused middle parameters from non-optional IIFE calls when
        // the corresponding argument is either unpassed or side-effect-free.
        let mut arg_mask = 0u64;
        if let Some(mut iife) = iife_call {
            let call_expr = iife.call;
            let arg_len = iife.arguments as usize;
            let mut checked = false;
            for index in 0..kept.items.min(64) {
                let Some(symbol) = self.visible(list.item(symbols, index), check_dynamic) else {
                    continue;
                };
                if (self.is_used)(symbol) {
                    continue;
                }
                if !checked {
                    if call_expr.optional(ast) || iife.has_spread(ast) {
                        break;
                    }
                    checked = true;
                }
                if index < arg_len {
                    let ArgumentData::Expr(arg) =
                        ast.argument_data(call_expr.arguments(ast).get_node(ast, index).unwrap())
                    else {
                        continue;
                    };
                    if !(self.is_pure_expr)(arg) {
                        continue;
                    }
                    kept.dropped_mask |= 1 << index;
                    arg_mask |= 1 << index;
                    self.dropped_args.push(arg);
                } else {
                    kept.dropped_mask |= 1 << index;
                }
            }
        }
        if kept.items == list.len() && kept.rest == list.has_rest() && kept.dropped_mask == 0 {
            self.undefined.truncate(undefined_start);
            return None;
        }
        Some((kept, arg_mask))
    }

    /// The symbol of a parameter that binds a single name, unless dynamic
    /// lookup can see it.
    #[inline]
    fn visible(&self, symbol: Option<SymbolId>, check_dynamic: bool) -> Option<SymbolId> {
        if check_dynamic {
            symbol.filter(|&symbol| !self.dynamic.contains(self.semantic, symbol))
        } else {
            symbol
        }
    }

    /// The extra length of the reads of `binding` that are shorthand
    /// property values when they become `void 0`: `{a}` becomes
    /// `{a:void 0}`. A renamed binding already prints `{a:b}`.
    fn shorthand_cost(
        &mut self,
        function: NodeId,
        binding: NodeId,
        name: usize,
        uses: &[ReferenceId],
    ) -> usize {
        let ast = self.ast;
        let semantic = self.semantic;
        let NodeKindData::BindingIdentifier(identifier) = ast.kind_data(binding) else {
            return 0;
        };
        if ast.get_utf8(identifier.name(ast)).len() != name {
            return 0;
        }
        let extent = self.order.extent(function);
        if (extent.end - extent.start) as usize * 8 < ast.node_count() {
            struct ShorthandReads<'a, 'b> {
                ast: &'b Ast<'a>,
                semantic: &'b Semantic<'a>,
                uses: &'b [ReferenceId],
                count: usize,
            }
            impl<'a> Visit<'a> for ShorthandReads<'a, '_> {
                const VISIT_TS_TYPES: bool = false;

                fn ast(&self) -> &Ast<'a> {
                    self.ast
                }

                #[inline]
                fn visit_object_property(&mut self, property: ObjectProperty) {
                    if property.shorthand(self.ast) {
                        let value = property.value(self.ast).node_id();
                        if self
                            .uses
                            .iter()
                            .any(|&id| self.semantic.reference(id).node == value)
                        {
                            self.count += 1;
                        }
                    }
                    property.visit_children_with(self);
                }
            }
            let mut finder = ShorthandReads {
                ast,
                semantic,
                uses,
                count: 0,
            };
            match ast.kind_data(function) {
                NodeKindData::Function(f) => f.visit_with(&mut finder),
                NodeKindData::ArrowFunctionExpression(a) => a.visit_with(&mut finder),
                _ => return 0,
            }
            return finder.count * (name + 1);
        }
        // Few huge functions get here, so shorthand properties are found when
        // first needed.
        let values = self.shorthand_values.get_or_insert_with(|| {
            let mut values = IdSet::with_capacity(ast.node_count());
            for (index, &kind) in ast.node_kinds().raw.iter().enumerate() {
                if kind == NodeKind::ObjectProperty
                    && let NodeKindData::ObjectProperty(property) =
                        ast.kind_data(NodeId::from_usize(index))
                    && property.shorthand(ast)
                {
                    values.insert(property.value(ast).node_id());
                }
            }
            values
        });
        let count = uses
            .iter()
            .filter(|id| values.contains(semantic.reference(**id).node))
            .count();
        count * (name + 1)
    }
}

/// The parameters of the function `function` and the binding of the
/// parameter at `index`, which binds a single name.
fn binding(ast: &Ast<'_>, function: NodeId, index: usize) -> Option<(FormalParameters, NodeId)> {
    let params = match ast.kind_data(function) {
        NodeKindData::Function(function) => function.params(ast),
        NodeKindData::ArrowFunctionExpression(arrow) => arrow.params(ast),
        _ => return None,
    };
    let item = ast.get_node_in_sub_range(params.items(ast).get(index)?);
    let FormalParameterItemData::FormalParameter(parameter) = ast.formal_parameter_item_data(item)
    else {
        return None;
    };
    let FormalParameterPatternData::BindingIdentifier(binding) =
        ast.formal_parameter_pattern_data(parameter.pattern(ast))
    else {
        return None;
    };
    Some((params, binding.node_id()))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{minify_stable, no_mangle};
    use crate::{CompressOptions, MinifierOptions};

    #[test]
    fn unused_call_arguments() {
        let opts = no_mangle();

        let out = minify_stable(
            "function f(x){function twice(a,b){return a+a}return twice(x,1)+twice(x,2)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(x){function twice(a,b){return a+a}return twice(x)+twice(x)}"
        );

        let out = minify_stable(
            "function f(x){function twice(a,b){return a+a}return twice(x,eff())+twice(x,2)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(x){function twice(a,b){return a+a}return twice(x,eff())+twice(x)}"
        );

        let out = minify_stable(
            "function f(x){function g(a,b=1){return a+a}return g(x,2)+g(x,3)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(x){function g(a,b=1){return a+a}return g(x,2)+g(x,3)}"
        );

        let out = minify_stable(
            "function f(x){function g(a,{b}){return a+a}return g(x,1)+g(x,2)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(x){function g(a,{b}){return a+a}return g(x,1)+g(x,2)}"
        );

        let out = minify_stable(
            "function f(x){function g(a,b){return a+arguments.length}return g(x,1)+g(x,2)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(x){function g(a,b){return a+arguments.length}return g(x,1)+g(x,2)}"
        );

        let out = minify_stable(
            "function f(arr){function twice(a,b){return a+a}return twice(...arr,1)+twice(arr,...arr)}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(arr){function twice(a,b){return a+a}return twice(...arr,1)+twice(arr,...arr)}"
        );

        let out = minify_stable(
            "function f(){function g(){return something()}function h(){return 1}return(0,g)(h)}",
            &opts,
        );
        assert_eq!(out, "function f(){return something()}");
    }

    #[test]
    fn iife_middle_parameters() {
        let no_arrows = MinifierOptions {
            define: None,
            compress: Some(CompressOptions {
                arrows: false,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let opts = no_mangle();

        let out = minify_stable(
            "function f(){return function(a,b,c){return bind(a,c)}(first(),0,third())}",
            &no_arrows,
        );
        assert_eq!(
            out,
            "function f(){return function(a,c){return bind(a,c)}(first(),third())}"
        );

        let out = minify_stable(
            "function f(){return function(a,b,c){return bind(a,c)}(first(),0,third())}",
            &opts,
        );
        assert_eq!(
            out,
            "function f(){return((a,c)=>bind(a,c))(first(),third())}"
        );

        let out = minify_stable(
            "function f(){return function(a,b,c){return bind(a,c)}(first(),eff(),third())}",
            &no_arrows,
        );
        assert_eq!(
            out,
            "function f(){return function(a,b,c){return bind(a,c)}(first(),eff(),third())}"
        );

        let out = minify_stable(
            "function f(){return function(a,b,c){return bind(a,c,arguments.length)}(first(),0,third())}",
            &no_arrows,
        );
        assert_eq!(
            out,
            "function f(){return function(a,b,c){return bind(a,c,arguments.length)}(first(),0,third())}"
        );

        let out = minify_stable(
            "function f(list){return function(a,b,c){return bind(a,c)}(...list)}",
            &no_arrows,
        );
        assert_eq!(
            out,
            "function f(list){return function(a,b,c){return bind(a,c)}(...list)}"
        );

        let out = minify_stable(
            "function f(){return function(a,b=1,c){return bind(a,c)}(first(),0,third())}",
            &no_arrows,
        );
        assert_eq!(
            out,
            "function f(){return function(a,b=1,c){return bind(a,c)}(first(),0,third())}"
        );
    }
}
