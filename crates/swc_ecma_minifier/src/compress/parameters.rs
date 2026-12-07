//! Removal of trailing parameters that a function does not need.
//!
//! The function of an immediately invoked function expression is not
//! exposed, so its `length` is not observable unless it reads its own name
//! or `arguments.callee`. Its trailing parameters can be removed when they
//! are unused, or when no argument is passed for them and nothing assigns
//! them: their reads are `undefined`, and are replaced with `void 0` when the
//! output does not get longer. This is `iife_params`. Other functions keep
//! their parameters unless `keep_fargs` is disabled.

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    ArgumentData, Ast, BindingIdentifier, Expr, ExprData, FormalParameterItemData,
    FormalParameterKind, FormalParameterPattern, FormalParameterPatternData, FormalParameters,
    FunctionType, NodeId, NodeKind, NodeKindData, SymbolId,
};
use swc_next_ecma_semantic::{NameResolution, ReferenceId, Semantic};

use super::{
    reduce::{self, Constant},
    value::skip_parentheses,
};
use crate::{CompressOptions, dynamic::DynamicScopes, id_set::IdSet};

/// The parameters that a function keeps: the number of items, and whether
/// it keeps its rest parameter.
#[derive(Clone, Copy)]
pub(super) struct Kept {
    items: usize,
    rest: bool,
}

/// Removes the parameters that `kept` drops from a parameter list.
pub(super) fn trim(ast: &mut Ast<'_>, params: FormalParameters, kept: Kept) {
    let mut items = params.items(ast);
    if kept.items < items.len() {
        items.split_off(kept.items);
        params.set_items(ast, items);
    }
    if !kept.rest {
        params.set_rest(ast, None);
    }
}

/// Whether `callee` is a function expression or an arrow function.
pub(super) fn is_function(ast: &Ast<'_>, callee: Expr) -> bool {
    matches!(
        ast.expr_data(skip_parentheses(ast, callee)),
        ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
    )
}

/// Decides the parameters that each function keeps, by function node, and
/// adds the reads of removed parameters that hold `undefined` to `inlined`.
///
/// `iife_calls` lists the calls of function expressions that the tree walk
/// of `Declarations::scan` found, and the calls that functions move to, or
/// is `None` when no walk ran. With `keep_fargs`, only these calls are
/// decided. Otherwise, or without the list, the arena is scanned here for
/// all functions and calls. A call whose callee is a reference in `moved`
/// calls the function that moves there; a function declaration loses its
/// name when it moves.
pub(super) fn trailing_parameters(
    ast: &Ast<'_>,
    iife_calls: Option<&[NodeId]>,
    moved: &FxHashMap<NodeId, Expr>,
    context: &reduce::Context<'_, '_>,
    inlined: &mut FxHashMap<NodeId, Constant>,
) -> FxHashMap<NodeId, Kept> {
    let semantic = context.semantic;
    let dynamic = context.dynamic;
    let options = context.options;
    let mut decisions = FxHashMap::default();
    if !options.iife_params && options.keep_fargs {
        return decisions;
    }
    let name_length = context.name_length;
    let mut context = Context {
        ast,
        semantic,
        dynamic,
        options,
        name_length,
        arguments: None,
        shorthand_values: None,
        undefined: Vec::new(),
    };
    let mut visit = |node: NodeId| match ast.kind_data(node) {
        NodeKindData::CallExpression(call) => {
            let mut callee = skip_parentheses(ast, call.callee(ast));
            if let Some(&function) = moved.get(&callee.node_id()) {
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
            if let Some(kept) = context.decide(function, params, Some((name, count))) {
                decisions.insert(function, kept);
            }
        }
        NodeKindData::Function(function) if !options.keep_fargs => {
            if let Some(kept) = context.decide(node, function.params(ast), None) {
                decisions.insert(node, kept);
            }
        }
        NodeKindData::ArrowFunctionExpression(arrow) if !options.keep_fargs => {
            if let Some(kept) = context.decide(node, arrow.params(ast), None) {
                decisions.insert(node, kept);
            }
        }
        _ => {}
    };
    match iife_calls {
        Some(calls) if options.keep_fargs => calls.iter().copied().for_each(&mut visit),
        _ => {
            // A moved function can follow its call in the arena.
            for kinds in [
                [NodeKind::Function, NodeKind::ArrowFunctionExpression],
                [NodeKind::CallExpression; 2],
            ] {
                for index in 0..ast.node_count() {
                    let node = NodeId::from_usize(index);
                    if kinds.contains(&ast.node_kind(node)) {
                        visit(node);
                    }
                }
            }
        }
    }
    for symbol in context.undefined {
        for id in semantic.uses(symbol) {
            inlined.insert(semantic.reference(*id).node, Constant::Undefined);
        }
    }
    decisions
}

struct Context<'s, 'a> {
    ast: &'s Ast<'a>,
    semantic: &'s Semantic<'a>,
    dynamic: &'s DynamicScopes,
    options: &'s CompressOptions,
    /// The printed length of each binding's name.
    name_length: &'s dyn Fn(&Ast<'_>, NodeId) -> usize,
    /// Functions whose own `arguments` object is referenced, collected when
    /// first needed.
    arguments: Option<IdSet<NodeId>>,
    /// The values of shorthand properties, collected when first needed.
    shorthand_values: Option<IdSet<NodeId>>,
    /// Removed parameters whose reads are `undefined`.
    undefined: Vec<SymbolId>,
}

impl Context<'_, '_> {
    /// Decides the parameters that a function keeps. `call` holds the name
    /// of an invoked function expression and the number of arguments, if it
    /// is known. Returns `None` when every parameter is kept.
    fn decide(
        &mut self,
        function: NodeId,
        params: FormalParameters,
        call: Option<(Option<BindingIdentifier>, Option<usize>)>,
    ) -> Option<Kept> {
        let ast = self.ast;
        let semantic = self.semantic;
        // A setter needs its parameter, and a method can be exposed.
        if call.is_none() && params.kind(ast) == FormalParameterKind::UniqueFormalParameters {
            return None;
        }
        let (remove_unused, count) = match call {
            Some((name, count)) => {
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
                )
            }
            None => (true, None),
        };
        let undefined_start = self.undefined.len();
        let mut kept = Kept {
            items: params.items(ast).len(),
            rest: params.rest(ast).is_some(),
        };
        if let Some(rest) = params.rest(ast) {
            match self.symbol(rest.argument(ast)) {
                Some((_, symbol)) if remove_unused && semantic.uses(symbol).is_empty() => {
                    kept.rest = false;
                }
                _ => return None,
            }
        }
        let items = params.items(ast);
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
            let uses = semantic.uses(symbol);
            if remove_unused && uses.is_empty() {
                kept.items = index;
                continue;
            }
            // Without an argument, a parameter that nothing assigns or
            // redeclares holds `undefined`. Its reads become `void 0`, and
            // the name and a comma are removed from the list. A read in the
            // default of an earlier parameter throws instead.
            let name = (self.name_length)(ast, binding);
            let mut declarations = semantic.declarations(symbol);
            if count.is_some_and(|count| index >= count)
                && !uses.is_empty()
                && uses.len() * "void 0".len() <= uses.len() * name + name + 1
                && declarations.next().is_some()
                && declarations.next().is_none()
                && uses.iter().all(|id| {
                    let reference = semantic.reference(*id);
                    reference.flags.is_read_only()
                        && reference.resolution() == NameResolution::Resolved(symbol)
                        && !reduce::contains(ast.span(params.node_id()), ast.span(reference.node))
                })
                && uses.len() * "void 0".len() + self.shorthand_cost(binding, name, uses)
                    <= uses.len() * name + name + 1
            {
                self.undefined.push(symbol);
                kept.items = index;
                continue;
            }
            break;
        }
        // `arguments.callee.length` reads the number of parameters. Few
        // functions lose parameters, so `arguments` is looked up last.
        if kept.items == items.len() && kept.rest == params.rest(ast).is_some()
            || ast.node_kind(function) == NodeKind::Function && self.uses_arguments(function)
        {
            self.undefined.truncate(undefined_start);
            return None;
        }
        Some(kept)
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
    fn shorthand_cost(&mut self, binding: NodeId, name: usize, uses: &[ReferenceId]) -> usize {
        let ast = self.ast;
        let semantic = self.semantic;
        let NodeKindData::BindingIdentifier(identifier) = ast.kind_data(binding) else {
            return 0;
        };
        if ast.get_utf8(identifier.name(ast)).len() != name {
            return 0;
        }
        // Few parameters get here, so shorthand properties are found when
        // first needed.
        let values = self.shorthand_values.get_or_insert_with(|| {
            let mut values = IdSet::default();
            for index in 0..ast.node_count() {
                let node = NodeId::from_usize(index);
                if ast.node_kind(node) == NodeKind::ObjectProperty
                    && let NodeKindData::ObjectProperty(property) = ast.kind_data(node)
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

    fn uses_arguments(&mut self, function: NodeId) -> bool {
        let semantic = self.semantic;
        let ast = self.ast;
        self.arguments
            .get_or_insert_with(|| {
                let mut functions = IdSet::default();
                for entry in semantic.iter_references() {
                    let reference = entry.reference;
                    if ast.get_utf8(reference.name).as_bytes() != b"arguments" {
                        continue;
                    }
                    // Arrow functions do not have their own `arguments`.
                    let mut scope = Some(reference.scope);
                    while let Some(id) = scope {
                        let node = semantic.scope(id).node;
                        if ast.node_kind(node) == NodeKind::Function {
                            functions.insert(node);
                            break;
                        }
                        scope = semantic.scope(id).parent;
                    }
                }
                functions
            })
            .contains(function)
    }
}
