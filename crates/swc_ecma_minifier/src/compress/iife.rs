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
    BindingIdentifier, BindingPattern, CallExpression, Class, ClassElement, ClassElementData, Decl,
    Expr, ExprData, FormalParameterItem, FormalParameterItemData, FormalParameterKind,
    FormalParameterPatternData, FormalParameters, Function, FunctionBody, FunctionType,
    IdentifierReference, NodeId, NodeKindData, ObjectProperty, ObjectPropertyKind, PropertyKey,
    ScopeId, Span, Stmt, StmtData, SubRange, SymbolId, TraverseAction, TraverseMut, TraverseMutCtx,
    TraverseMutWith, UnaryOperator, Visit, VisitWith,
};
use swc_next_ecma_semantic::{NameResolution, Semantic, scope::ScopeKind};

use super::{
    Compressor,
    reduce::{self, Declarations, Reduction, collect_callable},
    undefined,
    value::{Value, skip_parentheses},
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
    /// `a || b`, which leaves the other one, or both can be substituted when
    /// the argument is stable or a small constant.
    pairs: FxHashMap<NodeId, (Read, Read)>,
    /// Three or more reads of a parameter that nothing writes, by binding
    /// node, as a range of `many_reads`. Only allocated when a parameter has
    /// more than two reads.
    many: FxHashMap<NodeId, (u32, u32)>,
    /// The reads that the ranges in `many` index, one list after another.
    many_reads: Vec<Read>,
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
    /// Registers `cloned` as an additional read of the same parameter when a
    /// rewrite duplicates `original`.
    pub(super) fn record_cloned_read(&mut self, original: NodeId, cloned: NodeId) {
        if let Some((&binding, &Some(orig))) = self
            .reads
            .iter()
            .find(|&(_, read)| read.is_some_and(|r| r.node == original))
        {
            self.reads.remove(&binding);
            self.pairs.insert(
                binding,
                (
                    orig,
                    Read {
                        node: cloned,
                        nested: orig.nested,
                    },
                ),
            );
            return;
        }
        if let Some((&binding, &(r1, r2))) = self
            .pairs
            .iter()
            .find(|&(_, &(r1, r2))| r1.node == original || r2.node == original)
        {
            let nested = if r1.node == original {
                r1.nested
            } else {
                r2.nested
            };
            self.pairs.remove(&binding);
            let start = self.many_reads.len() as u32;
            self.many_reads.extend([
                r1,
                r2,
                Read {
                    node: cloned,
                    nested,
                },
            ]);
            self.many
                .insert(binding, (start, self.many_reads.len() as u32));
            return;
        }
        for range in self.many.values_mut() {
            let (start, end) = (range.0 as usize, range.1 as usize);
            if let Some(&orig) = self.many_reads[start..end]
                .iter()
                .find(|r| r.node == original)
            {
                // Only the last range can grow in place; move any other
                // range to the end of the list first.
                if end != self.many_reads.len() {
                    range.0 = self.many_reads.len() as u32;
                    self.many_reads.extend_from_within(start..end);
                }
                self.many_reads.push(Read {
                    node: cloned,
                    nested: orig.nested,
                });
                range.1 = self.many_reads.len() as u32;
                return;
            }
        }
    }

    /// Finds the parameters of function expressions and arrow functions,
    /// and of the function declarations that `reduce_funcs` can move.
    pub(super) fn build(
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        dynamic: &DynamicScopes,
        not_read_only: &IdSet<SymbolId>,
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
                if !call.optional(ast) && inlinable_body(ast, callee).is_some() {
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
                    (function.params(ast), Some(function.body(ast)))
                }
                NodeKindData::ArrowFunctionExpression(arrow) => {
                    if arrow.r#async(ast) {
                        continue;
                    }
                    let body = match ast.arrow_function_body_data(arrow.body(ast)) {
                        ArrowFunctionBodyData::FunctionBody(body) => Some(body),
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
                    not_read_only,
                    reduction,
                    &declarations.deleted,
                    &transparent,
                    item,
                    scope_id,
                    &mut inline.many_reads,
                ) else {
                    continue;
                };
                if let Some(body) = body_to_check.take()
                    && !may_inline_body(ast, body)
                {
                    if let (_, Reads::Many(start, _)) = result {
                        inline.many_reads.truncate(start as usize);
                    }
                    break;
                }
                match result {
                    (binding, Reads::One(read)) => {
                        inline.reads.insert(binding, read);
                    }
                    (binding, Reads::Pair(first, second)) => {
                        inline.pairs.insert(binding, (first, second));
                    }
                    (binding, Reads::Many(start, end)) => {
                        inline.many.insert(binding, (start, end));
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
    /// Three or more reads, in source order, as a range of the list that
    /// `parameter_read` appends them to.
    Many(u32, u32),
}

/// The surviving reads of a parameter after traversal rewrites.
enum SurvivingReads {
    None,
    One(Read),
    Pair([Read; 2]),
    Many(Vec<Read>),
}

impl SurvivingReads {
    fn as_slice(&self) -> &[Read] {
        match self {
            Self::None => &[],
            Self::One(read) => std::slice::from_ref(read),
            Self::Pair(pair) => pair,
            Self::Many(reads) => reads,
        }
    }
}

/// The binding of a parameter that is read outside nested functions and
/// classes, is never written, and is never the operand of `delete`, with its
/// live reads.
#[expect(clippy::too_many_arguments)]
fn parameter_read(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
    not_read_only: &IdSet<SymbolId>,
    reduction: &Reduction,
    deleted: &IdSet<NodeId>,
    transparent: &IdSet<NodeId>,
    item: FormalParameterItem,
    function: ScopeId,
    many_reads: &mut Vec<Read>,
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
    // Every use must be a read, also in code that the traversal removes,
    // where a write would still run until then.
    if not_read_only.contains(symbol) {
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
            || deleted.contains(reference.node)
        {
            return None;
        }
        let nested = read_nesting(semantic, transparent, reference.scope, function)?;
        Some(Read {
            node: reference.node,
            nested,
        })
    };
    let mut uses = reduction.live_uses(semantic, symbol);
    let reads = match (uses.next(), uses.next(), uses.next()) {
        (None, _, _) => Reads::One(None),
        (Some(first), None, _) => Reads::One(Some(read(first)?)),
        (Some(first), Some(second), None) => Reads::Pair(read(first)?, read(second)?),
        (Some(first), Some(second), Some(third)) => {
            let start = many_reads.len();
            for id in [first, second, third].into_iter().chain(uses) {
                let Some(read) = read(id) else {
                    many_reads.truncate(start);
                    return None;
                };
                many_reads.push(read);
            }
            Reads::Many(start as u32, many_reads.len() as u32)
        }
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

/// Whether `body` could compress into a single `return <expr>;`, a single
/// expression statement, or an empty body.
fn may_inline_body(ast: &Ast<'_>, body: FunctionBody) -> bool {
    if !body.directives(ast).is_empty() {
        return false;
    }
    let statements = body.body(ast);
    statements.is_empty()
        || block_may_return_only_value(ast, statements)
        || block_may_collapse_to_void(ast, statements)
}

fn block_may_collapse_to_void(ast: &Ast<'_>, statements: SubRange<Stmt>) -> bool {
    for id in statements.iter() {
        match ast.stmt_data(ast.get_node_in_sub_range(id)) {
            StmtData::BlockStatement(block) => {
                if !block_may_collapse_to_void(ast, block.body(ast)) {
                    return false;
                }
            }
            StmtData::IfStatement(if_stmt) => {
                if !stmt_may_collapse_to_void(ast, if_stmt.consequent(ast))
                    || if_stmt
                        .alternate(ast)
                        .is_some_and(|alt| !stmt_may_collapse_to_void(ast, alt))
                {
                    return false;
                }
            }
            StmtData::SwitchStatement(sw) => {
                if sw.cases(ast).iter().any(|id| {
                    !block_may_collapse_to_void(ast, ast.get_node_in_sub_range(id).consequent(ast))
                }) {
                    return false;
                }
            }
            StmtData::ExpressionStatement(_)
            | StmtData::EmptyStatement(_)
            | StmtData::ReturnStatement(_)
            | StmtData::BreakStatement(_)
            | StmtData::Declaration(_) => {}
            _ => return false,
        }
    }
    true
}

fn stmt_may_collapse_to_void(ast: &Ast<'_>, statement: Stmt) -> bool {
    match ast.stmt_data(statement) {
        StmtData::BlockStatement(block) => block_may_collapse_to_void(ast, block.body(ast)),
        StmtData::IfStatement(if_stmt) => {
            stmt_may_collapse_to_void(ast, if_stmt.consequent(ast))
                && if_stmt
                    .alternate(ast)
                    .is_none_or(|alt| stmt_may_collapse_to_void(ast, alt))
        }
        StmtData::SwitchStatement(sw) => sw.cases(ast).iter().all(|id| {
            block_may_collapse_to_void(ast, ast.get_node_in_sub_range(id).consequent(ast))
        }),
        StmtData::ExpressionStatement(_)
        | StmtData::EmptyStatement(_)
        | StmtData::ReturnStatement(_)
        | StmtData::BreakStatement(_) => true,
        _ => false,
    }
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
            StmtData::SwitchStatement(sw) => {
                if sw.cases(ast).iter().any(|id| {
                    block_may_return_only_value(ast, ast.get_node_in_sub_range(id).consequent(ast))
                }) {
                    return true;
                }
            }
            StmtData::TryStatement(_)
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
        StmtData::SwitchStatement(sw) => sw.cases(ast).iter().any(|id| {
            ast.get_node_in_sub_range(id)
                .consequent(ast)
                .iter()
                .any(|stmt_id| contains_return_value(ast, ast.get_node_in_sub_range(stmt_id)))
        }),
        _ => false,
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

/// The parameters and body outcome of a callee that `inline_call` can inline,
/// including void-returning single-expression and empty bodies.
fn inlinable_body(ast: &Ast<'_>, callee: Expr) -> Option<(FormalParameters, InlinedBody)> {
    match ast.expr_data(callee) {
        ExprData::Function(function)
            if function.id(ast).is_none() && !function.generator(ast) && !function.r#async(ast) =>
        {
            let body = body_outcome(ast, function.body(ast))?;
            if uses_function_context(ast, function) {
                return None;
            }
            Some((function.params(ast), body))
        }
        ExprData::ArrowFunctionExpression(arrow) if !arrow.r#async(ast) => {
            let body = match ast.arrow_function_body_data(arrow.body(ast)) {
                ArrowFunctionBodyData::Expr(value) => InlinedBody::Value(value),
                ArrowFunctionBodyData::FunctionBody(body) => body_outcome(ast, body)?,
            };
            let mut finder = Names { ast, found: false };
            callee.visit_with(&mut finder);
            (!finder.found).then_some((arrow.params(ast), body))
        }
        _ => None,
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
        if !matches!(
            ast.expr_data(callee),
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
        ) || self.candidates.inline.kept.contains(call.node_id())
            || super::inline::noinline(ast, ast.span(call.node_id()))
        {
            return None;
        }
        let (params, body) = inlinable_body(ast, callee)?;
        if params.rest(ast).is_some() {
            return None;
        }
        // Keep `/* @__PURE__ */` calls intact when their result is unused or
        // void so `drop_value` can eliminate the call and its body together.
        if (unused || !matches!(body, InlinedBody::Value(_)))
            && (super::effects::pure_arguments(ast, Expr::CallExpression(call)).is_some()
                || self.candidates.pure_calls.contains(call.node_id()))
        {
            return None;
        }
        let items = params.items(ast);
        let arguments = call.arguments(ast);
        let is_arrow = matches!(ast.expr_data(callee), ExprData::ArrowFunctionExpression(_));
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
        let value_expr = match body {
            InlinedBody::Value(expr) | InlinedBody::VoidExpr(expr) => Some(expr),
            InlinedBody::Empty => None,
        };
        let mut extra_cost: isize = 0;
        let mut planned: Vec<(SurvivingReads, Option<Expr>)> = Vec::new();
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
            let (binding, reads) = self.parameter_reads(ast, item)?;
            let slice = reads.as_slice();
            if value_expr.is_none() && !slice.is_empty() {
                return None;
            }
            match (argument, slice) {
                (None, []) => {}
                (Some(argument), []) => {
                    if !is_constant(ast, argument) {
                        return None;
                    }
                }
                (None, [_]) => {
                    planned.push((reads, None));
                }
                (Some(argument), &[read]) => {
                    let value = value_expr?;
                    if read.nested && !is_constant(ast, argument) && runs_later_in(ast, value, read)
                        || !self.is_movable_argument(ast, argument)
                    {
                        return None;
                    }
                    planned.push((reads, Some(argument)));
                }
                (None, many) => {
                    let count = many.len() as isize;
                    let param_len = ast.get_utf8(binding.name(ast)).len() as isize;
                    let arg_cost = "void 0".len() as isize;
                    extra_cost += count * arg_cost - (count * param_len + param_len);
                    planned.push((reads, None));
                }
                (Some(argument), many) => {
                    let value = value_expr?;
                    if !self.is_movable_argument(ast, argument) {
                        return None;
                    }
                    let constant = is_constant(ast, argument);
                    if !constant
                        && many
                            .iter()
                            .any(|&read| read.nested && runs_later_in(ast, value, read))
                    {
                        return None;
                    }
                    let arg_cost = movable_cost(ast, argument, self.options.booleans)? as isize;
                    let count = many.len() as isize;
                    let param_len = ast.get_utf8(binding.name(ast)).len() as isize;
                    extra_cost += count * arg_cost - (count * param_len + param_len + arg_cost);
                    planned.push((reads, Some(argument)));
                }
            }
        }
        if extra_cost > wrapper_savings {
            return None;
        }
        let Some(value) = value_expr else {
            return Some(undefined(ast, ast.span(call.node_id())));
        };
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
        let substituted = if planned.is_empty() {
            value
        } else {
            let mut replacements = FxHashMap::default();
            for (reads, argument) in planned {
                for (index, &read) in reads.as_slice().iter().enumerate() {
                    let expr = match argument {
                        None => undefined(ast, ast.span(read.node)),
                        Some(argument) if index == 0 => argument,
                        Some(argument) => self.clone_movable(ast, argument, ast.span(read.node)),
                    };
                    replacements.insert(read.node, expr);
                }
            }
            let mut substitute = Substitute {
                compressor: self,
                replacements,
                changed: Vec::new(),
            };
            let mut ctx = TraverseMutCtx::new(ast, ());
            match value.traverse_mut_with(&mut substitute, &mut ctx) {
                TraverseAction::ReplaceSkip(new)
                | TraverseAction::ReplaceContinue(new)
                | TraverseAction::ReplaceStop(new) => new,
                _ => value,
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

    /// The surviving reads of a parameter after traversal rewrites, along with
    /// its binding identifier. Returns `None` when the parameter does not
    /// qualify; see `Inline`.
    fn parameter_reads(
        &self,
        ast: &Ast<'_>,
        item: FormalParameterItem,
    ) -> Option<(BindingIdentifier, SurvivingReads)> {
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
            let reads = match read {
                None => SurvivingReads::None,
                Some(read) => SurvivingReads::One(read),
            };
            return Some((binding, reads));
        }
        if let Some(&(first, second)) = inline.pairs.get(&binding.node_id()) {
            let removed = self.removed_reads.borrow();
            let reads = match (removed.contains(first.node), removed.contains(second.node)) {
                (true, true) => SurvivingReads::None,
                (true, false) => SurvivingReads::One(second),
                (false, true) => SurvivingReads::One(first),
                (false, false) => SurvivingReads::Pair([first, second]),
            };
            return Some((binding, reads));
        }
        let &(start, end) = inline.many.get(&binding.node_id())?;
        let list = &inline.many_reads[start as usize..end as usize];
        let removed = self.removed_reads.borrow();
        let kept: Vec<Read> = list
            .iter()
            .copied()
            .filter(|read| !removed.contains(read.node))
            .collect();
        let reads = match kept.as_slice() {
            [] => SurvivingReads::None,
            &[one] => SurvivingReads::One(one),
            &[first, second] => SurvivingReads::Pair([first, second]),
            _ => SurvivingReads::Many(kept),
        };
        Some((binding, reads))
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
                if self.candidates.pure_reads.contains(orig_id) {
                    self.candidates.pure_reads.insert(new_id);
                }
                if self.candidates.local_references.contains(orig_id) {
                    self.candidates.local_references.insert(new_id);
                }
                if self.candidates.collapse.is_stable(orig_id) {
                    self.candidates.collapse.mark_stable(new_id);
                }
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
                self.candidates.collapse.is_stable(argument.node_id())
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

/// Finds `this`, `arguments`, `super`, and `new.target` in a function's own
/// context (matching `ArrowContext`), as well as direct `eval` calls and the
/// names `await` and `yield` anywhere inside the function (matching `Names`).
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
        }
        if let Some(super_class) = node.super_class(ast) {
            super_class.visit_with(self);
        }
        for id in node.body(ast).body(ast).iter() {
            match ast.class_element_data(ast.get_node_in_sub_range(id)) {
                ClassElementData::MethodDefinition(method) => {
                    for id in method.decorators(ast).iter() {
                        ast.get_node_in_sub_range(id).visit_with(self);
                    }
                    if method.computed(ast) {
                        method.key(ast).visit_with(self);
                    }
                    method.value(ast).visit_with(self);
                }
                ClassElementData::PropertyDefinition(property) => {
                    for id in property.decorators(ast).iter() {
                        ast.get_node_in_sub_range(id).visit_with(self);
                    }
                    if property.computed(ast) {
                        property.key(ast).visit_with(self);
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

    fn enter_node(&mut self, node: NodeKindData) {
        if self.found {
            return;
        }
        self.found = match node {
            NodeKindData::ThisExpression(_)
            | NodeKindData::Super(_)
            | NodeKindData::MetaProperty(_) => self.own_context,
            NodeKindData::CallExpression(call) => {
                crate::dynamic::direct_eval(self.ast, call).is_some()
            }
            NodeKindData::IdentifierReference(reference) => {
                let name = self.ast.get_utf8(reference.name(self.ast));
                matches!(name, "await" | "yield") || (self.own_context && name == "arguments")
            }
            NodeKindData::BindingIdentifier(binding) => {
                matches!(self.ast.get_utf8(binding.name(self.ast)), "await" | "yield")
            }
            _ => false,
        };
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
