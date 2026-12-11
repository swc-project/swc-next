//! Inlines calls to functions that only return a value (`inline`).
//!
//! Replaces a direct call to a function expression (or a single-use function
//! moved by `reduce_funcs`) with its returned expression when each parameter
//! can be safely substituted.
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
    Argument, ArgumentData, ArrowFunctionBodyData, ArrowFunctionExpression, AssignmentTarget, Ast,
    BindingIdentifier, BindingPattern, CallExpression, Class, ClassElement, Decl, Expr, ExprData,
    FormalParameterItem, FormalParameterItemData, FormalParameterKind, FormalParameterPatternData,
    FormalParameters, Function, FunctionBody, FunctionType, IdentifierReference, NodeId,
    NodeKindData, ObjectProperty, ObjectPropertyKind, PropertyKey, ScopeId, Stmt, StmtData,
    SubRange, TraverseAction, TraverseMut, TraverseMutCtx, TraverseMutWith, UnaryOperator, Visit,
    VisitWith,
};
use swc_next_ecma_semantic::{NameResolution, Semantic, scope::ScopeKind};

use super::{
    Compressor, FunctionContext,
    reduce::{Declarations, Reduction, collect_callable},
    undefined,
    value::skip_parentheses,
};
use crate::{dynamic::DynamicScopes, id_set::IdSet};

/// The parameters whose reads an inlined call can replace, decided before
/// the traversal.
#[derive(Default)]
pub(super) struct Inline {
    /// The only read of each parameter that is read at most once and that
    /// nothing writes, by binding node. `None` for an unused parameter.
    reads: FxHashMap<NodeId, Option<Read>>,
    /// The two reads of each parameter that is read twice and that nothing
    /// writes, by binding node. A rewrite can remove one of them, as in
    /// `a === null || a === void 0` to `a == null` and `a ? a : b` to
    /// `a || b`, which leaves the other one.
    pairs: FxHashMap<NodeId, (Read, Read)>,
    /// Calls that initialize a variable with the function that they return,
    /// as in `var a = (function () { return function () {}; })()`. The
    /// analysis does not see a function there, so `reduce_funcs` would move
    /// it only on a second pass.
    kept: IdSet<NodeId>,
    /// Reads that `collapse_vars` would target outside a function, and
    /// uses that a function would move to; see
    /// `Reduction::nested_collapse_reads` and `MovedFunctions::nested_uses`.
    blocked: IdSet<NodeId>,
}

/// The read of a parameter.
#[derive(Clone, Copy)]
struct Read {
    node: NodeId,
    /// Whether the read is in a nested function that is inlined first; see
    /// `runs_later`. If that function stays, it can declare a name that a
    /// moved read would take, so only a constant moves there; see
    /// `runs_later_in`.
    nested: bool,
}

impl Inline {
    /// Finds the parameters of function expressions and arrow functions,
    /// and of the function declarations that `reduce_funcs` can move.
    pub(super) fn build(
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        dynamic: &DynamicScopes,
        declarations: &Declarations,
        reduction: &Reduction,
    ) -> Self {
        let mut inline = Self::default();
        inline.blocked.extend(&reduction.nested_collapse_reads);
        inline.blocked.extend(&reduction.moved.nested_uses);
        // Functions that are called where they are written and only return
        // a value, which are inlined before the calls around them.
        let mut transparent = IdSet::default();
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
        let mut candidates = Vec::with_capacity(
            declarations.iife_calls.len()
                + declarations.inline_candidates.len()
                + reduction.moved.uses.len()
                + reduction.collapse_functions.len(),
        );
        for &node in &declarations.iife_calls {
            if let NodeKindData::CallExpression(call) = ast.kind_data(node) {
                let callee = skip_parentheses(ast, call.callee(ast));
                candidates.push(callee.node_id());
                if !call.optional(ast) && inlinable(ast, callee).is_some() {
                    transparent.insert(callee.node_id());
                }
            }
        }
        candidates.extend_from_slice(&declarations.inline_candidates);
        candidates.extend_from_slice(&reduction.collapse_functions);
        for &expr in reduction.moved.uses.values() {
            collect_callable(ast, expr, &mut candidates);
        }
        if candidates.is_empty() {
            return inline;
        }
        let max_candidate = candidates
            .iter()
            .map(|node| node.index() + 1)
            .max()
            .unwrap_or(0);
        let mut seen = IdSet::with_capacity(max_candidate);
        for node in candidates {
            if !seen.insert(node) {
                continue;
            }
            let (params, mut body_to_check) = match ast.kind_data(node) {
                NodeKindData::Function(function) => {
                    if function.generator(ast)
                        || function.r#async(ast)
                        || function.function_type(ast) == FunctionType::FunctionDeclaration
                            && !reduction.moved.declarations.contains(node)
                    {
                        continue;
                    }
                    let body = function.body(ast);
                    if body.body(ast).is_empty() {
                        continue;
                    }
                    (function.params(ast), Some(body))
                }
                NodeKindData::ArrowFunctionExpression(arrow) => {
                    if arrow.r#async(ast) {
                        continue;
                    }
                    let body = match ast.arrow_function_body_data(arrow.body(ast)) {
                        ArrowFunctionBodyData::FunctionBody(body) => {
                            if body.body(ast).is_empty() {
                                continue;
                            }
                            Some(body)
                        }
                        ArrowFunctionBodyData::Expr(_) => None,
                    };
                    (arrow.params(ast), body)
                }
                _ => continue,
            };
            let items = params.items(ast);
            if items.is_empty()
                || params.kind(ast) == FormalParameterKind::UniqueFormalParameters
                || params.rest(ast).is_some()
            {
                continue;
            }
            let Some(scope_id) = semantic.scope_of(node) else {
                continue;
            };
            if semantic.scope(scope_id).kind != ScopeKind::Function || dynamic.is_visible(scope_id)
            {
                continue;
            }
            for id in items.iter() {
                let item = ast.get_node_in_sub_range(id);
                let Some(result) = parameter_read(
                    ast,
                    semantic,
                    dynamic,
                    reduction,
                    &transparent,
                    item,
                    scope_id,
                ) else {
                    continue;
                };
                if let Some(body) = body_to_check.take()
                    && !may_return_only_value(ast, body)
                {
                    break;
                }
                match result {
                    (binding, Reads::One(read)) => {
                        inline.reads.insert(binding, read);
                    }
                    (binding, Reads::Pair(first, second)) => {
                        inline.pairs.insert(binding, (first, second));
                    }
                }
            }
        }
        inline
    }
}

/// The reads of a parameter.
enum Reads {
    /// The only read, or `None` for an unused parameter.
    One(Option<Read>),
    /// Two reads, in source order.
    Pair(Read, Read),
}

/// The binding of a parameter that is read at most twice, outside nested
/// functions and classes, and that nothing writes, with its reads.
fn parameter_read(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
    reduction: &Reduction,
    transparent: &IdSet<NodeId>,
    item: FormalParameterItem,
    function: ScopeId,
) -> Option<(NodeId, Reads)> {
    let FormalParameterItemData::FormalParameter(parameter) = ast.formal_parameter_item_data(item)
    else {
        return None;
    };
    if parameter.initializer(ast).is_some() {
        return None;
    }
    let FormalParameterPatternData::BindingIdentifier(binding) =
        ast.formal_parameter_pattern_data(parameter.pattern(ast))
    else {
        return None;
    };
    let symbol = semantic.symbol_of(binding.node_id())?;
    let all_uses = semantic.uses(symbol);
    let (first, second, live_count) = if all_uses.is_empty() {
        (None, None, 0)
    } else {
        let mut uses = reduction.live_uses(semantic, symbol);
        match (uses.next(), uses.next(), uses.next()) {
            (None, _, None) => (None, None, 0),
            (Some(first), None, None) => (Some(first), None, 1),
            (Some(first), Some(second), None) => (Some(first), Some(second), 2),
            _ => return None,
        }
    };
    // Every use must be a read, also in code that the traversal removes,
    // where a write would still run until then. When all uses are live,
    // `read` checks `is_read_only` for each one below.
    if all_uses.len() != live_count
        && all_uses
            .iter()
            .any(|id| !semantic.reference(*id).flags.is_read_only())
    {
        return None;
    }
    // A value in place of `__proto__` in `{ __proto__ }` sets the prototype.
    let sym_name = semantic.symbol(symbol).name;
    if sym_name.len() == 9 && ast.get_wtf8(sym_name).as_bytes() == b"__proto__" {
        return None;
    }
    let mut declarations = semantic.declarations(symbol);
    let (Some(declaration), None) = (declarations.next(), declarations.next()) else {
        return None;
    };
    if dynamic.is_visible(declaration.scope) {
        return None;
    }
    let read = |id| {
        let reference = semantic.reference(id);
        if !reference.flags.is_read_only()
            || reference.resolution() != NameResolution::Resolved(symbol)
        {
            return None;
        }
        let nested = read_nesting(semantic, transparent, reference.scope, function)?;
        Some(Read {
            node: reference.node,
            nested,
        })
    };
    let reads = match (first, second) {
        (None, _) => Reads::One(None),
        (Some(id), None) => Reads::One(Some(read(id)?)),
        (Some(first), Some(second)) => Reads::Pair(read(first)?, read(second)?),
    };
    Some((binding.node_id(), reads))
}

/// Checks whether `scope` runs synchronously inside `function` (at most inside
/// functions in `transparent`, which are inlined first). Returns `None` if it
/// is in a class, class static block, or non-transparent nested function;
/// otherwise returns `Some(nested)`, where `nested` tells whether it crossed a
/// transparent function.
fn read_nesting(
    semantic: &Semantic<'_>,
    transparent: &IdSet<NodeId>,
    scope: ScopeId,
    function: ScopeId,
) -> Option<bool> {
    let mut nested = false;
    let mut ancestor = Some(scope);
    while let Some(id) = ancestor {
        if id == function {
            return Some(nested);
        }
        let scope = semantic.scope(id);
        match scope.kind {
            ScopeKind::StaticBlock | ScopeKind::Class => return None,
            ScopeKind::Function => {
                if !transparent.contains(scope.node) {
                    return None;
                }
                nested = true;
            }
            _ => {}
        }
        ancestor = scope.parent;
    }
    None
}

/// Whether `body` could compress into a single `return <expr>;` statement.
/// Rejects bodies without a value-returning `return` statement or with a
/// top-level statement before any value-returning statement that compression
/// never eliminates or merges into a return expression.
fn may_return_only_value(ast: &Ast<'_>, body: FunctionBody) -> bool {
    block_may_return_only_value(ast, body.body(ast))
}

fn block_may_return_only_value(ast: &Ast<'_>, statements: SubRange<Stmt>) -> bool {
    for id in statements.iter() {
        match ast.stmt_data(ast.get_node_in_sub_range(id)) {
            StmtData::ReturnStatement(ret) => return ret.argument(ast).is_some(),
            StmtData::BlockStatement(block) => {
                if block_may_return_only_value(ast, block.body(ast)) {
                    return true;
                }
            }
            StmtData::IfStatement(if_stmt) => {
                if contains_return_value(ast, if_stmt.consequent(ast))
                    || if_stmt
                        .alternate(ast)
                        .is_some_and(|alt| contains_return_value(ast, alt))
                {
                    return true;
                }
            }
            StmtData::DoWhileStatement(stmt) => {
                if contains_return_value(ast, stmt.body(ast)) {
                    return true;
                }
            }
            StmtData::ForStatement(stmt) => {
                if contains_return_value(ast, stmt.body(ast)) {
                    return true;
                }
            }
            StmtData::WhileStatement(stmt) => {
                if contains_return_value(ast, stmt.body(ast)) {
                    return true;
                }
            }
            StmtData::TryStatement(_)
            | StmtData::SwitchStatement(_)
            | StmtData::ThrowStatement(_)
            | StmtData::WithStatement(_)
            | StmtData::LabeledStatement(_)
            | StmtData::ForInStatement(_)
            | StmtData::ForOfStatement(_) => return false,
            _ => {}
        }
    }
    false
}

fn contains_return_value(ast: &Ast<'_>, statement: Stmt) -> bool {
    match ast.stmt_data(statement) {
        StmtData::ReturnStatement(ret) => ret.argument(ast).is_some(),
        StmtData::BlockStatement(block) => block
            .body(ast)
            .iter()
            .any(|id| contains_return_value(ast, ast.get_node_in_sub_range(id))),
        StmtData::IfStatement(if_stmt) => {
            contains_return_value(ast, if_stmt.consequent(ast))
                || if_stmt
                    .alternate(ast)
                    .is_some_and(|alt| contains_return_value(ast, alt))
        }
        StmtData::DoWhileStatement(stmt) => contains_return_value(ast, stmt.body(ast)),
        StmtData::ForStatement(stmt) => contains_return_value(ast, stmt.body(ast)),
        StmtData::WhileStatement(stmt) => contains_return_value(ast, stmt.body(ast)),
        _ => false,
    }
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
    let mut finder = FunctionContext { ast, found: false };
    function.visit_with(&mut finder);
    finder.found
}

impl Compressor {
    /// Replaces a call of a function that only returns a value with the
    /// value, with each parameter read replaced with its argument.
    pub(super) fn inline_call(&mut self, ast: &mut Ast<'_>, call: CallExpression) -> Option<Expr> {
        if call.optional(ast) {
            return None;
        }
        let callee = skip_parentheses(ast, call.callee(ast));
        if !matches!(
            ast.expr_data(callee),
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
        ) || self.candidates.inline.kept.contains(call.node_id())
            || super::inline::noinline(ast, ast.span(call.node_id()))
        {
            return None;
        }
        let (params, value) = inlinable(ast, callee)?;
        if params.rest(ast).is_some() {
            return None;
        }
        let items = params.items(ast);
        let arguments = call.arguments(ast);
        let mut replacements = FxHashMap::default();
        for index in 0..items.len().max(arguments.len()) {
            let argument = match arguments
                .get_node(ast, index)
                .map(|id| ast.argument_data(id))
            {
                Some(ArgumentData::Expr(argument)) => Some(argument),
                Some(ArgumentData::SpreadElement(_)) => return None,
                None => None,
            };
            let Some(item) = items.get_node(ast, index) else {
                // An argument without a parameter is dropped.
                if argument.is_some_and(|argument| !is_constant(ast, argument)) {
                    return None;
                }
                continue;
            };
            let read = self.parameter_read(ast, item)?;
            match (argument, read) {
                (None, None) => {}
                // A parameter without an argument holds `undefined`.
                (None, Some(read)) => {
                    let span = ast.span(read.node);
                    replacements.insert(read.node, undefined(ast, span));
                }
                (Some(argument), None) => {
                    if !is_constant(ast, argument) {
                        return None;
                    }
                }
                (Some(argument), Some(read)) => {
                    if read.nested && !is_constant(ast, argument) && runs_later_in(ast, value, read)
                        || !self.is_movable_argument(ast, argument)
                    {
                        return None;
                    }
                    replacements.insert(read.node, argument);
                }
            }
        }
        // A value that moves out of its function must not give
        // `collapse_vars` a read that only a second pass would take.
        let mut finder = Blocked {
            ast,
            blocked: &self.candidates.inline.blocked,
            found: false,
        };
        value.visit_with(&mut finder);
        if finder.found {
            return None;
        }
        if replacements.is_empty() {
            return Some(value);
        }
        let mut substitute = Substitute {
            compressor: self,
            replacements,
            changed: Vec::new(),
        };
        let mut ctx = TraverseMutCtx::new(ast, ());
        Some(match value.traverse_mut_with(&mut substitute, &mut ctx) {
            TraverseAction::ReplaceSkip(new)
            | TraverseAction::ReplaceContinue(new)
            | TraverseAction::ReplaceStop(new) => new,
            _ => value,
        })
    }

    /// The only read of a parameter, or `None` when it is unused. Returns
    /// `None` too when the parameter does not qualify; see `Inline`.
    fn parameter_read(&self, ast: &Ast<'_>, item: FormalParameterItem) -> Option<Option<Read>> {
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
        let inline = &self.candidates.inline;
        if let Some(&read) = inline.reads.get(&binding.node_id()) {
            return Some(read);
        }
        // The read that a rewrite left.
        let &(first, second) = inline.pairs.get(&binding.node_id())?;
        let removed = self.removed_reads.borrow();
        if removed.contains(first.node) {
            Some(Some(second))
        } else if removed.contains(second.node) {
            Some(Some(first))
        } else {
            None
        }
    }

    /// Whether `argument` can move into the read of its parameter: its value
    /// and what runs before it cannot change.
    fn is_movable_argument(&self, ast: &Ast<'_>, argument: Expr) -> bool {
        let argument = skip_parentheses(ast, argument);
        match ast.expr_data(argument) {
            ExprData::IdentifierReference(_) => {
                self.candidates.collapse.is_stable(argument.node_id())
            }
            _ => is_constant(ast, argument),
        }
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

/// Whether `read` is still in a function or a class in `value`. A nested
/// function that was inlined before has moved its code out.
fn runs_later_in(ast: &Ast<'_>, value: Expr, read: Read) -> bool {
    let mut finder = Nested {
        ast,
        read: read.node,
        nested: true,
    };
    value.visit_with(&mut finder);
    finder.nested
}

/// Finds whether a read is in a function or a class, or is missing.
struct Nested<'a, 'b> {
    ast: &'b Ast<'a>,
    read: NodeId,
    nested: bool,
}

impl<'a> Visit<'a> for Nested<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    #[inline]
    fn visit_expr(&mut self, node: Expr) {
        if self.nested {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_function(&mut self, _node: Function) {}

    #[inline]
    fn visit_arrow_function_expression(&mut self, _node: ArrowFunctionExpression) {}

    #[inline]
    fn visit_class(&mut self, _node: Class) {}

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        if node.node_id() == self.read {
            self.nested = false;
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
        if !self.found {
            let name = node.name(self.ast);
            if name.len() == 5 && matches!(self.ast.get_utf8(name), "await" | "yield") {
                self.found = true;
            }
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

/// Finds the reads in `blocked`.
struct Blocked<'a, 'b> {
    ast: &'b Ast<'a>,
    blocked: &'b IdSet<NodeId>,
    found: bool,
}

impl<'a> Visit<'a> for Blocked<'a, '_> {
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
    fn visit_expr(&mut self, node: Expr) {
        if !self.found {
            node.visit_children_with(self);
        }
    }

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        if !self.found && self.blocked.contains(node.node_id()) {
            self.found = true;
        }
    }
}

/// Replaces parameter reads with their arguments in a returned value, and
/// compresses the expressions around them again.
struct Substitute<'c> {
    compressor: &'c mut Compressor,
    replacements: FxHashMap<NodeId, Expr>,
    /// Whether a descendant of each expression on the path was replaced.
    changed: Vec<bool>,
}

impl<'ast> TraverseMut<'ast> for Substitute<'_> {
    fn enter_expr(
        &mut self,
        node: Expr,
        _ctx: &mut TraverseMutCtx<'_, 'ast>,
    ) -> TraverseAction<Expr> {
        if let Some(argument) = self.replacements.remove(&node.node_id()) {
            if let Some(changed) = self.changed.last_mut() {
                *changed = true;
            }
            return TraverseAction::ReplaceSkip(argument);
        }
        if self.replacements.is_empty() {
            return TraverseAction::Skip;
        }
        self.changed.push(false);
        TraverseAction::Continue
    }

    fn exit_object_property(
        &mut self,
        node: ObjectProperty,
        ctx: &mut TraverseMutCtx<'_, 'ast>,
    ) -> TraverseAction<ObjectProperty> {
        // `{ a }` becomes `{ a: 1 }`, and `{ ["a"]: a }` becomes `{ a }`.
        let ast = &mut *ctx.ast;
        if self.compressor.options.properties {
            super::properties::object_property(ast, node);
        }
        super::update_shorthand(ast, node, self.compressor.options.target >= 2015);
        TraverseAction::Continue
    }

    fn exit_expr(
        &mut self,
        node: Expr,
        ctx: &mut TraverseMutCtx<'_, 'ast>,
    ) -> TraverseAction<Expr> {
        if !self.changed.pop().unwrap_or(false) {
            return TraverseAction::Continue;
        }
        if let Some(parent) = self.changed.last_mut() {
            *parent = true;
        }
        // The inlined body contained no direct eval. If its callee became
        // the identifier `eval` through substitution, keep the call indirect.
        if let ExprData::CallExpression(call) = ctx.ast.expr_data(node)
            && crate::dynamic::direct_eval(ctx.ast, call).is_some()
        {
            let callee = call.callee(ctx.ast);
            let indirect = super::unbound_value(ctx.ast, ctx.ast.span(callee.node_id()), callee);
            call.set_callee(ctx.ast, indirect);
        }
        match self.compressor.recompress(ctx.ast, node, 0) {
            Some(new) => TraverseAction::ReplaceSkip(new),
            None => TraverseAction::Continue,
        }
    }
}
