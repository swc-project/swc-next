//! Drops unused or unpassed trailing function parameters (`iife_params`,
//! `keep_fargs: false`).
//!
//! For IIFEs, unused trailing parameters and unpassed parameters (replacing
//! reads with `void 0` when shorter) are removed. Other functions keep their
//! parameters unless `keep_fargs` is disabled.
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
    ArgumentData, Ast, BindingIdentifier, CallExpression, Expr, ExprData, FormalParameterItemData,
    FormalParameterKind, FormalParameterPattern, FormalParameterPatternData, FormalParameters,
    FunctionType, NodeId, NodeKind, NodeKindData, ObjectProperty, SymbolId, Visit, VisitWith,
};
use swc_next_ecma_semantic::{NameResolution, ReferenceId, Semantic};

use super::{
    order::{Extent, TreeOrder},
    reduce::{self, Constant},
    value::skip_parentheses,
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

/// The fewest leading arguments a call to a function with `params` may need
/// (excluding `arguments` usage, which the caller checks). Returns `None` when
/// a used or non-identifier rest parameter can observe any number of arguments.
pub(super) fn max_needed_args(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    dynamic: Option<&DynamicScopes>,
    is_used: &dyn Fn(SymbolId) -> bool,
    params: FormalParameters,
) -> Option<usize> {
    if let Some(rest) = params.rest(ast) {
        let FormalParameterPatternData::BindingIdentifier(binding) =
            ast.formal_parameter_pattern_data(rest.argument(ast))
        else {
            return None;
        };
        let symbol = semantic.symbol_of(binding.node_id())?;
        if dynamic.is_some_and(|dynamic| dynamic.contains(semantic, symbol)) || is_used(symbol) {
            return None;
        }
    }
    let items = params.items(ast);
    let mut needed = items.len();
    while needed > 0 {
        let index = needed - 1;
        let item = ast.get_node_in_sub_range(items.get(index).unwrap());
        let FormalParameterItemData::FormalParameter(parameter) =
            ast.formal_parameter_item_data(item)
        else {
            break;
        };
        if parameter.initializer(ast).is_some() {
            break;
        }
        let FormalParameterPatternData::BindingIdentifier(binding) =
            ast.formal_parameter_pattern_data(parameter.pattern(ast))
        else {
            break;
        };
        let Some(symbol) = semantic.symbol_of(binding.node_id()) else {
            break;
        };
        if dynamic.is_some_and(|dynamic| dynamic.contains(semantic, symbol)) || is_used(symbol) {
            break;
        }
        needed = index;
    }
    Some(needed)
}

/// Outputs updated when `trailing_parameters` replaces unpassed parameter reads
/// with `undefined`.
pub(super) struct InlinedOutput<'a> {
    pub(super) values: &'a mut FxHashMap<NodeId, Constant>,
    pub(super) nodes: &'a mut IdSet<NodeId>,
    pub(super) recheck_extents: Option<&'a mut Vec<Extent>>,
}

/// Decides the parameters that each function keeps, by function node, and
/// returns the removed `(function, symbol)` parameters whose reads hold
/// `undefined`. A parameter that `is_used` rejects is unused: its reads are in
/// code that the traversal removes.
///
/// `iife_calls` lists the calls of function expressions that the tree walk
/// of `Declarations::scan` found, and the calls that functions move to, or
/// is `None` when no walk ran. With `keep_fargs`, only these calls are
/// decided. Otherwise, or without the list, the arena is scanned here for
/// all functions and calls. A call whose callee is a reference in `moved`
/// calls the function that moves there; a function declaration loses its
/// name when it moves.
#[expect(clippy::too_many_arguments)]
pub(super) fn trailing_parameters(
    ast: &Ast<'_>,
    iife_calls: Option<&[NodeId]>,
    moved: &FxHashMap<NodeId, Expr>,
    context: &reduce::Context<'_, '_>,
    is_used: &dyn Fn(SymbolId) -> bool,
    is_pure_expr: &dyn Fn(Expr) -> bool,
    trimmed_args: &mut FxHashMap<NodeId, TrimmedArgs>,
    dropped_args: &mut Vec<Expr>,
    shorthand_values: &mut Option<IdSet<NodeId>>,
) -> (FxHashMap<NodeId, Kept>, Vec<(NodeId, SymbolId)>) {
    let semantic = context.semantic;
    let dynamic = context.dynamic;
    let options = context.options;
    let mut decisions = FxHashMap::default();
    if !options.iife_params && options.keep_fargs {
        return (decisions, Vec::new());
    }
    let name_length = context.name_length;
    let mut context = Context {
        ast,
        semantic,
        dynamic,
        options,
        name_length,
        own_arguments: context.own_arguments,
        order: context.order,
        is_used,
        is_pure_expr,
        shorthand_values,
        undefined: Vec::new(),
    };
    let mut visit = |node: NodeId| match ast.kind_data(node) {
        NodeKindData::CallExpression(call) => {
            let mut callee = skip_parentheses(ast, call.callee(ast));
            if !moved.is_empty()
                && let Some(&function) = moved.get(&callee.node_id())
            {
                callee = function;
            }
            let (params, name) = match ast.expr_data(callee) {
                ExprData::Function(function) => (
                    function.params(ast),
                    function.id(ast).filter(|_| {
                        function.function_type(ast) != FunctionType::FunctionDeclaration
                    }),
                ),
                ExprData::ArrowFunctionExpression(arrow) => (arrow.params(ast), None),
                _ => return,
            };
            let items_len = params.items(ast).len();
            if items_len == 0 && params.rest(ast).is_none() {
                return;
            }
            let arguments = call.arguments(ast);
            // A spread argument can pass any number of arguments.
            let count = (!arguments.iter().any(|id| {
                matches!(
                    ast.argument_data(ast.get_node_in_sub_range(id)),
                    ArgumentData::SpreadElement(_)
                )
            }))
            .then_some(arguments.len());
            let function = callee.node_id();
            // Calls are visited after functions, so this replaces a decision
            // made without the call.
            if let Some((kept, arg_mask)) =
                context.decide(function, params, Some((name, count, call)), dropped_args)
            {
                decisions.insert(function, kept);
                if arg_mask != 0 {
                    let arg_len = arguments.len();
                    trimmed_args
                        .entry(call.node_id())
                        .and_modify(|existing| existing.dropped_mask |= arg_mask)
                        .or_insert(TrimmedArgs {
                            len: arg_len,
                            dropped_mask: arg_mask,
                        });
                }
            }
        }
        NodeKindData::Function(function) if !options.keep_fargs => {
            if let Some((kept, _)) = context.decide(node, function.params(ast), None, dropped_args)
            {
                decisions.insert(node, kept);
            }
        }
        NodeKindData::ArrowFunctionExpression(arrow) if !options.keep_fargs => {
            if let Some((kept, _)) = context.decide(node, arrow.params(ast), None, dropped_args) {
                decisions.insert(node, kept);
            }
        }
        _ => {}
    };
    match iife_calls {
        Some(calls) if options.keep_fargs => calls.iter().copied().for_each(&mut visit),
        Some(calls) => {
            // Visit functions first, then IIFE and moved calls.
            for (index, &kind) in ast.node_kinds().raw.iter().enumerate() {
                if matches!(kind, NodeKind::Function | NodeKind::ArrowFunctionExpression) {
                    visit(NodeId::from_usize(index));
                }
            }
            calls.iter().copied().for_each(&mut visit);
        }
        None => {
            // A moved function can follow its call in the arena.
            for kinds in [
                [NodeKind::Function, NodeKind::ArrowFunctionExpression],
                [NodeKind::CallExpression; 2],
            ] {
                for (index, &kind) in ast.node_kinds().raw.iter().enumerate() {
                    if kinds.contains(&kind) {
                        visit(NodeId::from_usize(index));
                    }
                }
            }
        }
    }
    (decisions, context.undefined)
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
            added |= inlined.nodes.insert(node);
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
}

impl Context<'_, '_> {
    /// Decides the parameters that a function keeps, along with a bitmask of
    /// removed IIFE call arguments. `call` holds the name of an invoked
    /// function expression, the number of arguments if known, and the call
    /// expression itself. Returns `None` when every parameter is kept.
    fn decide(
        &mut self,
        function: NodeId,
        params: FormalParameters,
        call: Option<(Option<BindingIdentifier>, Option<usize>, CallExpression)>,
        dropped_args: &mut Vec<Expr>,
    ) -> Option<(Kept, u64)> {
        let ast = self.ast;
        let semantic = self.semantic;
        // A setter needs its parameter, and a method can be exposed.
        if call.is_none() && params.kind(ast) == FormalParameterKind::UniqueFormalParameters {
            return None;
        }
        let (remove_unused, count, iife_call) = match call {
            Some((name, count, call_expr)) => {
                // The name can expose the function.
                if name.is_some_and(|name| {
                    semantic
                        .symbol_of(name.node_id())
                        .is_none_or(|symbol| !semantic.uses(symbol).is_empty())
                }) {
                    return None;
                }
                let iife_params = self.options.iife_params;
                (
                    iife_params || !self.options.keep_fargs,
                    count.filter(|_| iife_params),
                    iife_params.then_some(call_expr),
                )
            }
            None => (true, None, None),
        };
        // `arguments.callee.length` and `arguments[i]` observe parameters.
        if ast.node_kind(function) == NodeKind::Function && self.own_arguments.contains(function) {
            return None;
        }
        let undefined_start = self.undefined.len();
        let mut kept = Kept {
            items: params.items(ast).len(),
            rest: params.rest(ast).is_some(),
            dropped_mask: 0,
        };
        if let Some(rest) = params.rest(ast)
            && let Some((_, symbol)) = self.symbol(rest.argument(ast))
            && remove_unused
            && !(self.is_used)(symbol)
        {
            kept.rest = false;
        }
        let items = params.items(ast);
        // Trailing parameters can only be dropped without their arguments when
        // no rest parameter remains to collect shifted arguments.
        if !kept.rest {
            while kept.items > 0 {
                let index = kept.items - 1;
                let item = ast.get_node_in_sub_range(items.get(index).unwrap());
                let FormalParameterItemData::FormalParameter(parameter) =
                    ast.formal_parameter_item_data(item)
                else {
                    break;
                };
                if parameter.initializer(ast).is_some() {
                    break;
                }
                let Some((binding, symbol)) = self.symbol(parameter.pattern(ast)) else {
                    break;
                };
                if remove_unused && !(self.is_used)(symbol) {
                    kept.items = index;
                    continue;
                }
                // Without an argument, a parameter that nothing assigns or
                // redeclares holds `undefined`. Its reads become `void 0`, and
                // the name and a comma are removed from the list. A read in the
                // default of an earlier parameter throws instead.
                if !count.is_some_and(|count| index >= count) {
                    break;
                }
                let uses = semantic.uses(symbol);
                if uses.is_empty() {
                    break;
                }
                let name = (self.name_length)(ast, binding);
                let mut declarations = semantic.declarations(symbol);
                if uses.len() * "void 0".len() <= uses.len() * name + name + 1
                    && declarations.next().is_some()
                    && declarations.next().is_none()
                    && uses.iter().all(|id| {
                        let reference = semantic.reference(*id);
                        reference.flags.is_read_only()
                            && reference.resolution() == NameResolution::Resolved(symbol)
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
        if let (Some(call_expr), Some(arg_len)) = (iife_call, count)
            && !call_expr.optional(ast)
        {
            let arguments = call_expr.arguments(ast);
            for index in 0..kept.items.min(64) {
                let item = ast.get_node_in_sub_range(items.get(index).unwrap());
                let FormalParameterItemData::FormalParameter(parameter) =
                    ast.formal_parameter_item_data(item)
                else {
                    continue;
                };
                if parameter.initializer(ast).is_some() {
                    continue;
                }
                let Some((_, symbol)) = self.symbol(parameter.pattern(ast)) else {
                    continue;
                };
                if (self.is_used)(symbol) {
                    continue;
                }
                if index < arg_len {
                    let ArgumentData::Expr(arg) =
                        ast.argument_data(arguments.get_node(ast, index).unwrap())
                    else {
                        continue;
                    };
                    if !(self.is_pure_expr)(arg) {
                        continue;
                    }
                    kept.dropped_mask |= 1 << index;
                    arg_mask |= 1 << index;
                    dropped_args.push(arg);
                } else {
                    kept.dropped_mask |= 1 << index;
                }
            }
        }
        if kept.items == items.len()
            && kept.rest == params.rest(ast).is_some()
            && kept.dropped_mask == 0
        {
            self.undefined.truncate(undefined_start);
            return None;
        }
        Some((kept, arg_mask))
    }

    /// The binding and the symbol of a parameter that binds a single name
    /// and that dynamic lookup cannot see.
    fn symbol(&self, pattern: FormalParameterPattern) -> Option<(NodeId, SymbolId)> {
        let FormalParameterPatternData::BindingIdentifier(binding) =
            self.ast.formal_parameter_pattern_data(pattern)
        else {
            return None;
        };
        let symbol = self.semantic.symbol_of(binding.node_id())?;
        (!self.dynamic.contains(self.semantic, symbol)).then_some((binding.node_id(), symbol))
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
