//! Constant-branch and unreachable-statement dead-code analysis (`dead_code`).
//!
//! Resolves constant `if`, conditional, logical, and `switch` tests and marks
//! unreachable branches and statements after jumps while preserving hoisted
//! `var` declarations.
//!
//! ```js
//! // Before
//! function f() {
//!   const flag = false;
//!   if (flag) drop();
//!   if (check() && flag) drop();
//!   return 1;
//!   unreachable();
//! }
//!
//! // After
//! function f() {
//!   check();
//!   return 1;
//! }
//! ```

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    ArgumentData, ArrowFunctionBodyData, Ast, BinaryExpression, BinaryOperator, BindingIdentifier,
    CallExpression, DeclData, ExportSpecifier, Expr, ExprData, ForStatementInitData,
    FormalParameterItemData, FormalParameterPatternData, FunctionBody, IdentifierReference,
    JsxIdentifier, LogicalOperator, NodeId, NodeKind, NodeKindData, Stmt, StmtData, SubRange,
    SymbolId, UnaryOperator, VariableDeclarator, VariableKind, Visit, VisitWith,
};
use swc_next_ecma_semantic::{ReferenceId, Semantic, SymbolFlags};

use super::{
    Context, Declarations, Reduction, References,
    eval::{Callee, Eval, MAX_CALL_CONSTANT_DEPTH, keeps_left},
};
use crate::{
    compress::{
        annotations::noinline,
        iife, tails,
        value::{Value, skip_parentheses},
        values_strict_eq,
    },
    dynamic::DynamicScopes,
    id_set::IdSet,
};

/// What the traversal does with a branch.
pub(super) enum BranchDecision {
    /// The test is not constant yet.
    Pending,
    /// The traversal keeps the branch.
    Never,
    /// The test is constant. `first` tells whether the traversal keeps the
    /// first branch, and `dead` holds the code that it removes. With
    /// `keep_test`, only the truthiness of the test is constant, and the
    /// traversal keeps its side effects.
    Decided {
        first: bool,
        dead: [Option<Skipped>; 2],
        keep_test: bool,
    },
}

/// Why the truthiness of an expression is not known.
#[derive(Clone, Copy)]
enum Undecided {
    Pending,
    Never,
}

impl From<Undecided> for BranchDecision {
    fn from(undecided: Undecided) -> Self {
        match undecided {
            Undecided::Pending => Self::Pending,
            Undecided::Never => Self::Never,
        }
    }
}

/// How a call of a function ends, unless it throws or does not end.
enum Outcome {
    /// It always returns the same expression, or `undefined` for `None`.
    Returns(Option<Expr>),
    /// The statements end without a `return`.
    Falls,
    /// Not known, or not known yet.
    Undecided(Undecided),
}

/// Code that a decided branch skips.
#[derive(Clone, Copy)]
pub(super) enum Skipped {
    Stmt(Stmt),
    Expr(Expr),
}

/// Cached truthiness classification for a called function symbol within one
/// `decide_branches` round.
#[derive(Clone, Copy)]
enum CachedFunction {
    Known(bool),
    Pending,
    Param(usize),
}

/// Tracks undecided `LogicalExpression` and `ConditionalExpression` branches
/// within one `decide_branches` round so enclosing expressions and tests
/// (`a || b || c`, `if (a && b)`, `if (!(a && b))`, `if (a ? b : c)`) skip
/// re-evaluating already-undecided subexpressions.
pub(super) struct BranchCache {
    last_pending: Option<NodeId>,
    last_never: Option<NodeId>,
    last_never_truthiness: Option<NodeId>,
    pending: IdSet<NodeId>,
    never: IdSet<NodeId>,
    /// The truthiness of logical and conditional expressions and of the values
    /// that functions return, or whether it can still become constant, so
    /// nested groups are not walked again for each operator.
    truthiness: FxHashMap<NodeId, Result<bool, Undecided>>,
    /// The logical, conditional, and call expressions whose truthiness never
    /// becomes constant, which most are.
    never_truthiness: IdSet<NodeId>,
    /// The functions that return values with no known truthiness.
    unknown_functions: IdSet<SymbolId>,
    /// Non-`Never` results of local functions by symbol, avoiding repeated
    /// `local_function` and `returned_parameter` lookups on repeated calls.
    known_functions: FxHashMap<SymbolId, CachedFunction>,
    /// Functions currently being inspected in `function_truthiness`, used to
    /// detect recursion without polluting `truthiness`.
    in_progress: [Option<NodeId>; MAX_CALL_CONSTANT_DEPTH as usize],
    /// The number of functions around the expression that is inspected; see
    /// `Reduction::returned_truthiness`.
    call_depth: u8,
    /// Whether the current `function_truthiness` or `outcome` inspection hit
    /// `MAX_CALL_CONSTANT_DEPTH` or an active recursion cycle.
    hit_limit: bool,
    /// Whether a test calls a function with an undecided `if` statement.
    awaits_returns: bool,
    /// Whether a test has a known truthiness and a value that can still become
    /// constant.
    awaits_value: bool,
}

impl BranchCache {
    #[inline]
    pub(super) fn contains_never(&self, node: NodeId) -> bool {
        self.last_never == Some(node) || self.never.contains(node)
    }

    #[inline]
    pub(super) fn contains_pending(&self, node: NodeId) -> bool {
        self.last_pending == Some(node) || self.pending.contains(node)
    }

    #[inline]
    fn known_truthiness(&self, node: NodeId) -> Option<Result<bool, Undecided>> {
        if self.last_never_truthiness == Some(node) || self.never_truthiness.contains(node) {
            return Some(Err(Undecided::Never));
        }
        if self.truthiness.is_empty() {
            return None;
        }
        self.truthiness.get(&node).copied()
    }

    #[inline]
    fn record_truthiness(&mut self, node: NodeId, result: Result<bool, Undecided>) {
        if matches!(result, Err(Undecided::Never)) {
            if (self.call_depth == 0 || !self.hit_limit)
                && let Some(prev) = self.last_never_truthiness.replace(node)
            {
                self.never_truthiness.insert(prev);
            }
        } else {
            self.truthiness.insert(node, result);
        }
    }

    #[inline]
    fn record_never(&mut self, node: NodeId) {
        if let Some(prev) = self.last_never.replace(node) {
            self.never.insert(prev);
        }
    }

    #[inline]
    fn record_pending(&mut self, node: NodeId) {
        if let Some(prev) = self.last_pending.replace(node) {
            self.pending.insert(prev);
        }
    }
}

impl Reduction {
    /// A newly resolved function can decide another test without inlining any
    /// new reads. Bound chains of such calls like nested constant evaluation.
    pub(super) fn reduce_branches(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &mut Declarations,
    ) -> bool {
        let mut joined = false;
        for round in 0..=MAX_CALL_CONSTANT_DEPTH {
            let if_start = self.decided_if_starts.len();
            joined |= self.decide_branches(ast, context, declarations, round != 0);
            let mut ready = std::mem::take(&mut self.ready);
            let has_unreachable = self.remove_unreachable(ast, context, declarations, &mut ready);
            self.ready = ready;
            if (if_start == self.decided_if_starts.len() && !has_unreachable)
                || !context.options.inline
            {
                break;
            }
            if !self.resolve_returns(ast, context, declarations, if_start, has_unreachable)
                && !self.awaits_returns
            {
                break;
            }
        }
        joined
    }

    /// Decides the branches whose tests became constant, and removes the
    /// code that they skip. Returns whether a kept branch adds `var`
    /// declarations to the top level.
    fn decide_branches(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &mut Declarations,
        recheck_calls: bool,
    ) -> bool {
        let inputs = (self.inlined.len(), self.moved.candidates_len());
        if !recheck_calls
            && !self.settles_tests
            && self.decided_with == Some(inputs)
            && self.recheck_extents.is_empty()
        {
            return false;
        }
        let fresh = self.decided_with.replace(inputs).is_none();
        let recheck_extents = std::mem::take(&mut self.recheck_extents);
        if !fresh
            && self.pending_branches.is_empty()
            && self.kept_branches.is_empty()
            && recheck_extents.is_empty()
        {
            return false;
        }
        let mut decided = Vec::new();
        // The logical and conditional expressions left undecided in this round,
        // split into those that may still become constant and those that never
        // will. Branches are listed after their children, so a subexpression
        // comes before the expression or statement that holds it.
        let large = fresh && declarations.branches.len() >= 256;
        let mut cache = BranchCache {
            last_pending: None,
            last_never: None,
            last_never_truthiness: None,
            pending: IdSet::default(),
            never: if large {
                IdSet::with_capacity(ast.node_count())
            } else {
                IdSet::default()
            },
            truthiness: FxHashMap::default(),
            never_truthiness: if large {
                IdSet::with_capacity(ast.node_count())
            } else {
                IdSet::default()
            },
            unknown_functions: IdSet::default(),
            known_functions: FxHashMap::default(),
            in_progress: [None; MAX_CALL_CONSTANT_DEPTH as usize],
            call_depth: 0,
            hit_limit: false,
            awaits_returns: false,
            awaits_value: false,
        };
        if fresh {
            let mut pending = Vec::new();
            for &(node, branch_start) in &declarations.branches {
                match self.branch(ast, context, declarations, node, &mut cache) {
                    BranchDecision::Pending => {
                        pending.push((node, branch_start));
                    }
                    BranchDecision::Never => self.keep_if(ast, node),
                    BranchDecision::Decided {
                        first,
                        dead,
                        keep_test,
                    } => {
                        decided.push((node, branch_start, first, dead, keep_test));
                    }
                }
            }
            self.pending_branches = pending;
        } else if !recheck_extents.is_empty() {
            let mut existing = IdSet::default();
            for &(node, _) in &self.pending_branches {
                existing.insert(node);
            }
            let mut pending = Vec::new();
            for &(node, branch_start) in &declarations.branches {
                if !existing.contains(node)
                    && (self.branches_set.contains(node)
                        || !recheck_extents
                            .iter()
                            .any(|extent| extent.contains_start(branch_start)))
                {
                    continue;
                }
                match self.branch(ast, context, declarations, node, &mut cache) {
                    BranchDecision::Pending => {
                        pending.push((node, branch_start));
                    }
                    BranchDecision::Never => self.keep_if(ast, node),
                    BranchDecision::Decided {
                        first,
                        dead,
                        keep_test,
                    } => {
                        decided.push((node, branch_start, first, dead, keep_test));
                    }
                }
            }
            self.pending_branches = pending;
        } else {
            let mut pending = std::mem::take(&mut self.pending_branches);
            pending.retain(|&(node, branch_start)| {
                match self.branch(ast, context, declarations, node, &mut cache) {
                    BranchDecision::Pending => true,
                    BranchDecision::Never => {
                        self.keep_if(ast, node);
                        false
                    }
                    BranchDecision::Decided {
                        first,
                        dead,
                        keep_test,
                    } => {
                        decided.push((node, branch_start, first, dead, keep_test));
                        false
                    }
                }
            });
            self.pending_branches = pending;
        }
        self.awaits_returns = cache.awaits_returns;
        self.awaits_value = cache.awaits_value;
        let mut joined = false;
        let mut ready = std::mem::take(&mut self.ready);
        self.release_tests(ast, context, declarations, &cache, &mut ready);
        for (node, branch_start, first, dead, keep_test) in decided {
            // The removed statement, and the `if` statement whose kept
            // branch can join the top level.
            let (removed, statement) = match ast.kind_data(node) {
                NodeKindData::IfStatement(statement) => (
                    if first {
                        statement.alternate(ast)
                    } else {
                        Some(statement.consequent(ast))
                    },
                    Some(Stmt::IfStatement(statement)),
                ),
                NodeKindData::WhileStatement(statement) => (Some(statement.body(ast)), None),
                NodeKindData::ForStatement(statement) => (Some(statement.body(ast)), None),
                _ => {
                    self.branches.insert(node, first);
                    self.branches_set.insert(node);
                    if keep_test {
                        self.kept_tests.insert(node);
                        self.kept_branches.push((node, branch_start));
                    }
                    for skipped in dead.into_iter().flatten() {
                        self.remove_dead(ast, context, skipped, &mut ready);
                    }
                    continue;
                }
            };
            // A function declaration in a removed branch is hoisted, so
            // the traversal keeps the statement.
            if removed.is_some_and(|removed| hoists_function(ast, removed)) {
                continue;
            }
            self.branches.insert(node, first);
            if keep_test {
                self.kept_tests.insert(node);
                self.kept_branches.push((node, branch_start));
            }
            if self.branches_set.insert(node) && statement.is_some() {
                self.decided_if_starts.push(branch_start);
            }
            for skipped in dead.into_iter().flatten() {
                self.remove_dead(ast, context, skipped, &mut ready);
            }
            if let Some(statement) = statement
                && declarations.top_level_ifs.contains(node)
            {
                joined |= declarations.top_level_statement(ast, statement, &self.branches);
            }
        }
        self.ready = ready;
        joined
    }

    /// Remembers that the traversal keeps the `if` statement at `node`, so a
    /// test that calls its function does not wait for it.
    #[inline]
    fn keep_if(&mut self, ast: &Ast<'_>, node: NodeId) {
        if ast.node_kind(node) == NodeKind::IfStatement {
            self.kept_ifs.insert(node);
        }
    }

    /// Removes the kept tests that have no side effects anymore. In
    /// `if (DEBUG && false)`, the read of an outer `const DEBUG = false` can
    /// throw until it is inlined. The function around a released `if`
    /// statement can then return a constant; see `live_return`.
    fn release_tests(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        cache: &BranchCache,
        ready: &mut Vec<SymbolId>,
    ) {
        let mut kept = std::mem::take(&mut self.kept_branches);
        kept.retain(|&(node, branch_start)| {
            let (test, is_statement) = match ast.kind_data(node) {
                NodeKindData::IfStatement(statement) => (statement.test(ast), true),
                NodeKindData::ConditionalExpression(conditional) => (conditional.test(ast), false),
                _ => return true,
            };
            let constant = matches!(
                self.eval_branch(ast, context, declarations, test, cache),
                Eval::Constant(_)
            );
            if !constant && !(context.options.side_effects && self.expr_is_pure(ast, context, test))
            {
                return true;
            }
            self.kept_tests.remove(node);
            if is_statement {
                self.decided_if_starts.push(branch_start);
            }
            self.remove_dead(ast, context, Skipped::Expr(test), ready);
            false
        });
        self.kept_branches = kept;
    }

    /// What the traversal does with the branch at `node`; see
    /// `Compressor::exit_branch`, `Compressor::conditional`, and
    /// `Compressor::logical`.
    /// `cache` holds the logical expressions left undecided in this round.
    fn branch(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        node: NodeId,
        cache: &mut BranchCache,
    ) -> BranchDecision {
        // A test that can never become constant is not inspected again.
        let eval_test = |expr: Expr, cache: &BranchCache| match self.eval_branch(
            ast,
            context,
            declarations,
            expr,
            cache,
        ) {
            Eval::Constant(value) => value.to_boolean().ok_or(BranchDecision::Never),
            Eval::Pending => Err(BranchDecision::Pending),
            Eval::Never => Err(BranchDecision::Never),
        };
        // A test that is not constant can still have a constant truthiness, as
        // `a() && false` does. Its side effects stay.
        let decide_test = |expr: Expr, cache: &mut BranchCache| match eval_test(expr, cache) {
            Ok(test) => Ok((test, false)),
            Err(undecided) => {
                let undecided_t = match undecided {
                    BranchDecision::Pending => Undecided::Pending,
                    _ => Undecided::Never,
                };
                let test = self.truthiness_after_eval(
                    ast,
                    context,
                    declarations,
                    expr,
                    undecided_t,
                    cache,
                )?;
                let keep_test =
                    !context.options.side_effects || !self.expr_is_pure(ast, context, expr);
                // The reads in a removed test are not inlined anymore, so the
                // value of `flag && false ? a : b` would never become constant.
                if !keep_test && !self.settles_tests && matches!(undecided, BranchDecision::Pending)
                {
                    cache.awaits_value = true;
                    return Err(BranchDecision::Pending);
                }
                Ok((test, keep_test))
            }
        };
        let (first, dead, keep_test) = match ast.kind_data(node) {
            NodeKindData::IfStatement(statement) => {
                let (test, keep_test) = match decide_test(statement.test(ast), cache) {
                    Ok(test) => test,
                    Err(decision) => return decision,
                };
                let dead = if test {
                    statement.alternate(ast)
                } else {
                    Some(statement.consequent(ast))
                };
                let dead = dead.map(Skipped::Stmt);
                let test_expr = (!keep_test).then(|| Skipped::Expr(statement.test(ast)));
                (test, [dead, test_expr], keep_test)
            }
            NodeKindData::WhileStatement(statement) => {
                match eval_test(statement.test(ast), cache) {
                    Err(decision) => return decision,
                    Ok(true) => return BranchDecision::Never,
                    Ok(false) => (
                        false,
                        [Some(Skipped::Stmt(statement.body(ast))), None],
                        false,
                    ),
                }
            }
            NodeKindData::ForStatement(statement) => {
                // A lexical initializer is scoped to the loop.
                let lexical = statement.init(ast).is_some_and(|init| {
                    matches!(ast.for_statement_init_data(init),
                        ForStatementInitData::VariableDeclaration(declaration)
                            if declaration.kind(ast) != VariableKind::Var)
                });
                let Some(test_expr) = statement.test(ast).filter(|_| !lexical) else {
                    return BranchDecision::Never;
                };
                match eval_test(test_expr, cache) {
                    Err(decision) => return decision,
                    Ok(true) => return BranchDecision::Never,
                    Ok(false) => (
                        false,
                        [
                            Some(Skipped::Stmt(statement.body(ast))),
                            statement.update(ast).map(Skipped::Expr),
                        ],
                        false,
                    ),
                }
            }
            NodeKindData::ConditionalExpression(conditional) => {
                let (test, keep_test) = match decide_test(conditional.test(ast), cache) {
                    Ok(test) => test,
                    Err(BranchDecision::Pending) => {
                        cache.record_pending(node);
                        return BranchDecision::Pending;
                    }
                    Err(BranchDecision::Never) => {
                        cache.record_never(node);
                        return BranchDecision::Never;
                    }
                    Err(decision) => return decision,
                };
                let dead = if test {
                    conditional.alternate(ast)
                } else {
                    conditional.consequent(ast)
                };
                let test_expr = (!keep_test).then(|| Skipped::Expr(conditional.test(ast)));
                (test, [Some(Skipped::Expr(dead)), test_expr], keep_test)
            }
            NodeKindData::LogicalExpression(logical) => {
                // The value of an undecided logical expression is not
                // constant, so the chain `a || b || c` is not inspected again
                // for each operator; see `eval_cached`.
                let left = skip_parentheses(ast, logical.left(ast));
                let decision = match self.eval_branch(ast, context, declarations, left, cache) {
                    Eval::Constant(value) => {
                        keeps_left(logical.operator(ast), value).ok_or(BranchDecision::Never)
                    }
                    Eval::Pending => Err(BranchDecision::Pending),
                    Eval::Never => Err(BranchDecision::Never),
                };
                let keep_left = match decision {
                    Ok(keep_left) => keep_left,
                    Err(undecided) => {
                        // `a() && false` has no constant value, but `b()` never
                        // runs in `a() && false && b()`.
                        let undecided_t = match undecided {
                            BranchDecision::Pending => Undecided::Pending,
                            _ => Undecided::Never,
                        };
                        let truthiness = match logical.operator(ast) {
                            LogicalOperator::NullishCoalescing => Err(Undecided::Never),
                            operator => {
                                let result = self.truthiness_after_eval(
                                    ast,
                                    context,
                                    declarations,
                                    left,
                                    undecided_t,
                                    cache,
                                );
                                if matches!(result, Err(Undecided::Never))
                                    && !matches!(
                                        ast.expr_data(left),
                                        ExprData::LogicalExpression(_)
                                            | ExprData::ConditionalExpression(_)
                                    )
                                {
                                    cache.record_truthiness(left.node_id(), Err(Undecided::Never));
                                }
                                result.map(|value| value == (operator == LogicalOperator::Or))
                            }
                        };
                        match truthiness {
                            Ok(true) => {
                                // The value can still become constant.
                                if matches!(undecided, BranchDecision::Pending) {
                                    cache.record_pending(node);
                                } else {
                                    cache.record_never(node);
                                }
                                true
                            }
                            Err(Undecided::Pending) => {
                                cache.record_pending(node);
                                return BranchDecision::Pending;
                            }
                            _ => {
                                if matches!(undecided, BranchDecision::Pending) {
                                    cache.record_pending(node);
                                } else {
                                    cache.record_never(node);
                                }
                                return undecided;
                            }
                        }
                    }
                };
                let dead = keep_left.then(|| Skipped::Expr(logical.right(ast)));
                (keep_left, [dead, None], false)
            }
            _ => return BranchDecision::Never,
        };
        BranchDecision::Decided {
            first,
            dead,
            keep_test,
        }
    }

    /// Like `truthiness`, when `eval_branch(expr)` already returned no boolean
    /// constant (`undecided`), avoiding a second `eval_branch` walk on leaf,
    /// binary, unary, and call expressions.
    fn truthiness_after_eval(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
        undecided: Undecided,
        cache: &mut BranchCache,
    ) -> Result<bool, Undecided> {
        let expr = skip_parentheses(ast, expr);
        match ast.expr_data(expr) {
            ExprData::UnaryExpression(unary) => match unary.operator(ast) {
                UnaryOperator::Void => Ok(false),
                UnaryOperator::LogicalNot => {
                    let arg = unary.argument(ast);
                    if context.options.evaluate {
                        self.truthiness_after_eval(
                            ast,
                            context,
                            declarations,
                            arg,
                            undecided,
                            cache,
                        )
                        .map(|value| !value)
                    } else {
                        self.truthiness(ast, context, declarations, arg, cache)
                            .map(|value| !value)
                    }
                }
                _ => Err(undecided),
            },
            ExprData::SequenceExpression(sequence) => {
                let last = sequence.expressions(ast).last().unwrap();
                self.truthiness(
                    ast,
                    context,
                    declarations,
                    ast.get_node_in_sub_range(last),
                    cache,
                )
            }
            ExprData::ConditionalExpression(_) | ExprData::LogicalExpression(_) => {
                self.truthiness(ast, context, declarations, expr, cache)
            }
            ExprData::BinaryExpression(binary) => match undecided {
                Undecided::Pending => Err(Undecided::Pending),
                Undecided::Never => {
                    match self.known_binary_value(ast, context, declarations, binary, cache) {
                        Eval::Constant(value) => value.to_boolean().ok_or(Undecided::Never),
                        Eval::Pending => Err(Undecided::Pending),
                        Eval::Never => Err(Undecided::Never),
                    }
                }
            },
            ExprData::CallExpression(call) => {
                self.call_truthiness_after_eval(ast, context, declarations, call, undecided, cache)
            }
            _ => Err(undecided),
        }
    }

    /// The truthiness of `expr`, which can be constant when its value is not:
    /// `a() && false` is falsy, and `a() || true` is truthy. The traversal
    /// decides the tests that become constant there in the same way; see
    /// `Compressor::always`.
    fn truthiness(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
        cache: &mut BranchCache,
    ) -> Result<bool, Undecided> {
        let expr = skip_parentheses(ast, expr);
        let id = expr.node_id();
        if cache.last_never_truthiness == Some(id) || cache.never_truthiness.contains(id) {
            return Err(Undecided::Never);
        }
        match ast.expr_data(expr) {
            ExprData::UnaryExpression(unary)
                if unary.operator(ast) == UnaryOperator::LogicalNot =>
            {
                self.truthiness(ast, context, declarations, unary.argument(ast), cache)
                    .map(|value| !value)
            }
            ExprData::UnaryExpression(unary) if unary.operator(ast) == UnaryOperator::Void => {
                Ok(false)
            }
            ExprData::SequenceExpression(sequence) => {
                let last = sequence.expressions(ast).last().unwrap();
                self.truthiness(
                    ast,
                    context,
                    declarations,
                    ast.get_node_in_sub_range(last),
                    cache,
                )
            }
            ExprData::ConditionalExpression(conditional) => {
                if !cache.truthiness.is_empty()
                    && let Some(&known) = cache.truthiness.get(&id)
                {
                    return known;
                }
                let result =
                    match self.truthiness(ast, context, declarations, conditional.test(ast), cache)
                    {
                        Ok(true) => self.truthiness(
                            ast,
                            context,
                            declarations,
                            conditional.consequent(ast),
                            cache,
                        ),
                        Ok(false) => self.truthiness(
                            ast,
                            context,
                            declarations,
                            conditional.alternate(ast),
                            cache,
                        ),
                        Err(test) => {
                            let first = self.truthiness(
                                ast,
                                context,
                                declarations,
                                conditional.consequent(ast),
                                cache,
                            );
                            let second = self.truthiness(
                                ast,
                                context,
                                declarations,
                                conditional.alternate(ast),
                                cache,
                            );
                            match ((first, second), test) {
                                ((Ok(first), Ok(second)), _) if first == second => Ok(first),
                                (_, Undecided::Pending) => Err(Undecided::Pending),
                                ((Err(Undecided::Never), _) | (_, Err(Undecided::Never)), _)
                                | ((Ok(_), Ok(_)), _) => Err(Undecided::Never),
                                _ => Err(Undecided::Pending),
                            }
                        }
                    };
                cache.record_truthiness(id, result);
                result
            }
            ExprData::LogicalExpression(logical) => {
                if !cache.truthiness.is_empty()
                    && let Some(&known) = cache.truthiness.get(&id)
                {
                    return known;
                }
                let left = logical.left(ast);
                let right = logical.right(ast);
                let result = match logical.operator(ast) {
                    LogicalOperator::NullishCoalescing => {
                        match self.known_value(ast, context, declarations, left, cache) {
                            Eval::Constant(value) => {
                                match keeps_left(LogicalOperator::NullishCoalescing, value) {
                                    Some(false) => {
                                        self.truthiness(ast, context, declarations, right, cache)
                                    }
                                    _ => value.to_boolean().ok_or(Undecided::Never),
                                }
                            }
                            Eval::Pending => Err(Undecided::Pending),
                            Eval::Never => Err(Undecided::Never),
                        }
                    }
                    // Either operand decides the result with this truthiness.
                    operator => {
                        let decisive = operator == LogicalOperator::Or;
                        match self.truthiness(ast, context, declarations, right, cache) {
                            Ok(right) if right == decisive => Ok(decisive),
                            right => match (
                                self.truthiness(ast, context, declarations, left, cache),
                                right,
                            ) {
                                (Ok(left), _) if left == decisive => Ok(decisive),
                                (Ok(_), Ok(_)) => Ok(!decisive),
                                (Err(Undecided::Pending), _) | (_, Err(Undecided::Pending)) => {
                                    Err(Undecided::Pending)
                                }
                                _ => Err(Undecided::Never),
                            },
                        }
                    }
                };
                cache.record_truthiness(id, result);
                result
            }
            ExprData::CallExpression(call) => {
                match self.eval_branch(ast, context, declarations, expr, cache) {
                    Eval::Constant(value) => value.to_boolean().ok_or(Undecided::Never),
                    Eval::Pending => self.call_truthiness_after_eval(
                        ast,
                        context,
                        declarations,
                        call,
                        Undecided::Pending,
                        cache,
                    ),
                    Eval::Never => self.call_truthiness_after_eval(
                        ast,
                        context,
                        declarations,
                        call,
                        Undecided::Never,
                        cache,
                    ),
                }
            }
            _ => match self.known_value(ast, context, declarations, expr, cache) {
                Eval::Constant(value) => value.to_boolean().ok_or(Undecided::Never),
                Eval::Pending => Err(Undecided::Pending),
                Eval::Never => Err(Undecided::Never),
            },
        }
    }

    /// The truthiness of `call` after `eval_branch(call)` returned `undecided`,
    /// unwrapping its callee once for both `returned_ident` and
    /// `returned_truthiness`.
    fn call_truthiness_after_eval(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        call: CallExpression,
        undecided: Undecided,
        cache: &mut BranchCache,
    ) -> Result<bool, Undecided> {
        if !context.options.inline || call.optional(ast) {
            return Err(undecided);
        }
        // The annotation keeps only this call opaque, not the other calls of
        // the function.
        if !ast.comments().is_empty() && noinline(ast, ast.span(call.node_id())) {
            return Err(undecided);
        }
        let mut pending = matches!(undecided, Undecided::Pending);
        let callee_expr = skip_parentheses(ast, call.callee(ast));
        let (symbol, callee) = match ast.expr_data(callee_expr) {
            ExprData::IdentifierReference(ident) => {
                let callee_id = ident.node_id();
                if !pending && self.is_candidate_callee(ast, context, declarations, callee_id) {
                    match self.returned_ident(ast, context, declarations, callee_id) {
                        Eval::Constant(value) => {
                            return value.to_boolean().ok_or(Undecided::Never);
                        }
                        Eval::Pending => pending = true,
                        Eval::Never => {}
                    }
                }
                let semantic = context.semantic;
                let Some(use_id) = semantic.reference_of(callee_id) else {
                    return Err(if pending {
                        Undecided::Pending
                    } else {
                        Undecided::Never
                    });
                };
                let Some(symbol) = semantic.reference(use_id).symbol else {
                    return Err(if pending {
                        Undecided::Pending
                    } else {
                        Undecided::Never
                    });
                };
                if cache.unknown_functions.contains(symbol) {
                    return Err(if pending {
                        Undecided::Pending
                    } else {
                        Undecided::Never
                    });
                }
                if !cache.known_functions.is_empty()
                    && let Some(&cached) = cache.known_functions.get(&symbol)
                {
                    let result = match cached {
                        CachedFunction::Known(value) => Ok(value),
                        CachedFunction::Pending => Err(Undecided::Pending),
                        CachedFunction::Param(position) => self.returned_parameter_truthiness(
                            ast,
                            context,
                            declarations,
                            call,
                            position,
                            cache,
                        ),
                    };
                    return if pending {
                        result.map_err(|_| Undecided::Pending)
                    } else {
                        result
                    };
                }
                let Some(callee) =
                    self.called_symbol_function(ast, context, declarations, use_id, symbol)
                else {
                    cache.unknown_functions.insert(symbol);
                    return Err(if pending {
                        Undecided::Pending
                    } else {
                        Undecided::Never
                    });
                };
                (Some(symbol), callee)
            }
            ExprData::Function(function) if !function.generator(ast) && !function.r#async(ast) => {
                (None, Callee::Function(function))
            }
            ExprData::ArrowFunctionExpression(arrow) if !arrow.r#async(ast) => {
                (None, Callee::Arrow(arrow))
            }
            _ => {
                return Err(if pending {
                    Undecided::Pending
                } else {
                    Undecided::Never
                });
            }
        };
        if let Callee::Function(function) = callee
            && function.body(ast).body(ast).len() > 4
        {
            if let Some(symbol) = symbol {
                cache.unknown_functions.insert(symbol);
            }
            return Err(if pending {
                Undecided::Pending
            } else {
                Undecided::Never
            });
        }
        // The result of `function id(value) { return value }` depends on the
        // call.
        if let Some(position) = returned_parameter(ast, context, callee) {
            if let Some(symbol) = symbol {
                cache
                    .known_functions
                    .insert(symbol, CachedFunction::Param(position));
            }
            let result = self.returned_parameter_truthiness(
                ast,
                context,
                declarations,
                call,
                position,
                cache,
            );
            return if pending {
                result.map_err(|_| Undecided::Pending)
            } else {
                result
            };
        }
        let prev_limit = cache.hit_limit;
        cache.hit_limit = false;
        let result = self.function_truthiness(ast, context, declarations, callee, cache);
        let hit_limit = cache.hit_limit;
        cache.hit_limit = prev_limit || hit_limit;
        if let Some(symbol) = symbol {
            match result {
                Ok(value) => {
                    cache
                        .known_functions
                        .insert(symbol, CachedFunction::Known(value));
                }
                Err(Undecided::Pending) => {
                    cache
                        .known_functions
                        .insert(symbol, CachedFunction::Pending);
                }
                Err(Undecided::Never) if cache.call_depth == 0 || !hit_limit => {
                    cache.unknown_functions.insert(symbol);
                }
                Err(Undecided::Never) => {}
            }
        }
        if pending {
            result.map_err(|_| Undecided::Pending)
        } else {
            result
        }
    }

    fn returned_parameter_truthiness(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        call: CallExpression,
        position: usize,
        cache: &mut BranchCache,
    ) -> Result<bool, Undecided> {
        let mut returned = None;
        for (index, id) in call.arguments(ast).iter().take(position + 1).enumerate() {
            match ast.argument_data(ast.get_node_in_sub_range(id)) {
                ArgumentData::Expr(argument) if index == position => returned = Some(argument),
                ArgumentData::Expr(_) => {}
                ArgumentData::SpreadElement(_) => return Err(Undecided::Never),
            }
        }
        returned.map_or(Ok(false), |argument| {
            self.truthiness(ast, context, declarations, argument, cache)
        })
    }

    fn function_truthiness(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        callee: Callee,
        cache: &mut BranchCache,
    ) -> Result<bool, Undecided> {
        let id = callee.node_id();
        if let Some(known) = cache.known_truthiness(id) {
            return known;
        }
        let depth = cache.call_depth;
        if depth >= MAX_CALL_CONSTANT_DEPTH
            || cache.in_progress[..depth as usize].contains(&Some(id))
        {
            cache.hit_limit = true;
            return Err(Undecided::Never);
        }
        // A recursive call has no known result.
        cache.in_progress[depth as usize] = Some(id);
        cache.call_depth = depth + 1;
        let prev_limit = cache.hit_limit;
        cache.hit_limit = false;
        let outcome = match callee {
            Callee::Function(function) => {
                self.body_outcome(ast, context, declarations, function.body(ast), cache)
            }
            Callee::Arrow(arrow) => match ast.arrow_function_body_data(arrow.body(ast)) {
                ArrowFunctionBodyData::Expr(value) => Outcome::Returns(Some(value)),
                ArrowFunctionBodyData::FunctionBody(body) => {
                    self.body_outcome(ast, context, declarations, body, cache)
                }
            },
        };
        let result = match outcome {
            Outcome::Returns(Some(value)) => {
                self.truthiness(ast, context, declarations, value, cache)
            }
            Outcome::Returns(None) | Outcome::Falls => Ok(false),
            Outcome::Undecided(undecided) => {
                if matches!(undecided, Undecided::Pending) {
                    cache.awaits_returns = true;
                }
                Err(undecided)
            }
        };
        let hit_limit = cache.hit_limit;
        cache.hit_limit = prev_limit || hit_limit;
        cache.call_depth = depth;
        if depth == 0 || !hit_limit || !matches!(result, Err(Undecided::Never)) {
            cache.record_truthiness(id, result);
        }
        result
    }

    /// How a call of a function with a short `body` ends.
    fn body_outcome(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        body: FunctionBody,
        cache: &mut BranchCache,
    ) -> Outcome {
        let statements = body.body(ast);
        if statements.len() > 4 {
            return Outcome::Undecided(Undecided::Never);
        }
        self.outcome(ast, context, declarations, statements, cache)
    }

    /// How the statements of a function end. The statements before the
    /// `return` statement, and the tests of decided `if` statements, can have
    /// effects.
    fn outcome(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        statements: SubRange<Stmt>,
        cache: &mut BranchCache,
    ) -> Outcome {
        for id in statements.iter() {
            let mut statement = ast.get_node_in_sub_range(id);
            while !self.dead.contains(statement.node_id()) {
                match ast.stmt_data(statement) {
                    StmtData::ReturnStatement(statement) => {
                        return Outcome::Returns(statement.argument(ast));
                    }
                    StmtData::IfStatement(branch) => {
                        let node = statement.node_id();
                        let Some(&first) = self.branches.get(&node) else {
                            if self.kept_ifs.contains(node) {
                                return Outcome::Undecided(Undecided::Never);
                            }
                            let test = branch.test(ast);
                            let prev_limit = cache.hit_limit;
                            cache.hit_limit = false;
                            let never =
                                match self.eval_branch(ast, context, declarations, test, cache) {
                                    Eval::Never => matches!(
                                        self.truthiness_after_eval(
                                            ast,
                                            context,
                                            declarations,
                                            test,
                                            Undecided::Never,
                                            cache,
                                        ),
                                        Err(Undecided::Never)
                                    ),
                                    _ => false,
                                };
                            let hit_limit = cache.hit_limit;
                            cache.hit_limit = prev_limit || hit_limit;
                            return Outcome::Undecided(if never && !hit_limit {
                                Undecided::Never
                            } else {
                                Undecided::Pending
                            });
                        };
                        let kept = if first {
                            Some(branch.consequent(ast))
                        } else {
                            branch.alternate(ast)
                        };
                        match kept {
                            Some(kept) => statement = kept,
                            None => break,
                        }
                    }
                    StmtData::BlockStatement(block) => {
                        match self.outcome(ast, context, declarations, block.body(ast), cache) {
                            Outcome::Falls => break,
                            outcome => return outcome,
                        }
                    }
                    StmtData::ExpressionStatement(_) | StmtData::Declaration(_) => break,
                    _ => return Outcome::Undecided(Undecided::Never),
                }
            }
        }
        Outcome::Falls
    }

    /// The value of `expr`, which can have side effects: the arguments do not
    /// change a constant result, as in `isDebug(getName()) === true`.
    fn known_value<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
        cache: &BranchCache,
    ) -> Eval<'a> {
        let expr = skip_parentheses(ast, expr);
        match self.eval_branch(ast, context, declarations, expr, cache) {
            Eval::Never => match ast.expr_data(expr) {
                ExprData::CallExpression(_) => self.returned(ast, context, declarations, expr),
                ExprData::BinaryExpression(binary) => {
                    self.known_binary_value(ast, context, declarations, binary, cache)
                }
                _ => Eval::Never,
            },
            value => value,
        }
    }

    /// Evaluates a `BinaryExpression` whose `eval_branch` returned `Eval::Never`
    /// when at least one operand is a call that may return a constant value.
    fn known_binary_value<'a>(
        &self,
        ast: &Ast<'a>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        binary: BinaryExpression,
        cache: &BranchCache,
    ) -> Eval<'a> {
        if !context.options.evaluate || !context.options.inline {
            return Eval::Never;
        }
        let operator = binary.operator(ast);
        if matches!(operator, BinaryOperator::In | BinaryOperator::Instanceof) {
            return Eval::Never;
        }
        let left = skip_parentheses(ast, binary.left(ast));
        let right = skip_parentheses(ast, binary.right(ast));
        let left_call = matches!(ast.expr_data(left), ExprData::CallExpression(_));
        let right_call = matches!(ast.expr_data(right), ExprData::CallExpression(_));
        if !left_call && !right_call {
            return Eval::Never;
        }
        let operand = |expr: Expr, is_call: bool| match self.eval_branch(
            ast,
            context,
            declarations,
            expr,
            cache,
        ) {
            Eval::Never if is_call => self.returned(ast, context, declarations, expr),
            value => value,
        };
        let left_val = operand(left, left_call);
        if matches!(left_val, Eval::Never) {
            return Eval::Never;
        }
        let right_val = operand(right, right_call);
        match (left_val, right_val) {
            (Eval::Constant(left), Eval::Constant(right)) => {
                Value::binary(ast, operator, left, right).map_or(Eval::Never, Eval::Constant)
            }
            (_, Eval::Never) => Eval::Never,
            _ => Eval::Pending,
        }
    }

    /// Records the statements that follow a `return`, `throw`, `break`, or
    /// `continue` in a statement list below the top level, and marks their
    /// references as removed. A statement that hoists a function stays, and
    /// so does one that declares a name that code outside the removed
    /// statements reads or writes, such as a function that stays: a `var`
    /// there holds `undefined`, and a lexical binding there is in its
    /// temporal dead zone. A name that code outside the program can see,
    /// such as a `var` in a block at the top level of a script, stays too.
    pub(super) fn remove_unreachable(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        ready: &mut Vec<SymbolId>,
    ) -> bool {
        // The AST and the semantic model stay fixed during reduction. Only a
        // newly decided `if` branch can change which statements always jump.
        let decided_if_count = self.decided_if_starts.len();
        if self.unreachable_branches.replace(decided_if_count) == Some(decided_if_count) {
            return false;
        }
        let has_always = !declarations.always_jump_lists.is_empty();
        let has_cond = decided_if_count > 0 && !declarations.conditional_jump_lists.is_empty();
        if !has_always && !has_cond {
            return false;
        }
        let semantic = context.semantic;
        // Each unreachable statement, with the references in it.
        let mut candidates = Vec::new();
        let branches = &self.branches;
        let branches_set = &self.branches_set;
        let mut scan_list = |list: SubRange<Stmt>| {
            let len = list.len();
            if len <= 1 {
                return;
            }
            let mut iter = list.iter();
            let mut found_jump = false;
            // The last statement has no statements after it.
            for _ in 0..len - 1 {
                let id = iter.next().unwrap();
                let statement = ast.get_node_in_sub_range(id);
                if always_jumps(ast, branches, branches_set, statement) {
                    found_jump = true;
                    break;
                }
            }
            if !found_jump {
                return;
            }
            for id in iter {
                let statement = ast.get_node_in_sub_range(id);
                if !hoists_function(ast, statement) {
                    let mut references = References {
                        ast,
                        semantic,
                        found: Vec::new(),
                    };
                    statement.visit_with(&mut references);
                    let nodes = references
                        .found
                        .iter()
                        .map(|&id| semantic.reference(id).node)
                        .collect::<Vec<_>>();
                    candidates.push((statement, nodes));
                }
            }
        };
        for &list in &declarations.always_jump_lists {
            scan_list(list);
        }
        if has_cond {
            if self.decided_if_starts.len() <= 8 {
                let starts = &self.decided_if_starts;
                for &(list, extent) in &declarations.conditional_jump_lists {
                    if starts.iter().any(|&start| extent.contains_start(start)) {
                        scan_list(list);
                    }
                }
            } else {
                let mut starts = self.decided_if_starts.clone();
                starts.sort_unstable();
                for &(list, extent) in &declarations.conditional_jump_lists {
                    let idx = starts.partition_point(|&start| start < extent.start);
                    if starts.get(idx).is_some_and(|&start| start < extent.end) {
                        scan_list(list);
                    }
                }
            }
        }
        if candidates.is_empty() {
            return false;
        }
        // A use in another removed statement is not a use. A statement that
        // stays makes its uses count again, so this repeats until no more
        // statements stay.
        loop {
            let mut removed = IdSet::default();
            for (_, nodes) in &candidates {
                for &node in nodes {
                    removed.insert(node);
                }
            }
            let count = candidates.len();
            candidates.retain(|&(statement, _)| {
                !declares_used_outside(ast, context, declarations, statement, &removed)
            });
            if candidates.len() == count {
                break;
            }
        }
        let any = !candidates.is_empty();
        for (statement, _) in candidates {
            self.unreachable.insert(statement.node_id());
            self.remove_dead(ast, context, Skipped::Stmt(statement), ready);
        }
        any
    }

    /// Marks the references in skipped code as removed. The skipped code is
    /// walked by node, so a node elsewhere that shares a source span, as a
    /// clone from a transform does, stays a use.
    pub(super) fn remove_dead(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        skipped: Skipped,
        ready: &mut Vec<SymbolId>,
    ) {
        self.dead_revision = self.dead_revision.wrapping_add(1);
        let mut walker = DeadCode {
            ast,
            semantic: context.semantic,
            dead: &mut self.dead,
            references: Vec::new(),
        };
        match skipped {
            Skipped::Stmt(statement) => {
                self.dead_statements = self.dead_statements.wrapping_add(1);
                walker.visit_stmt(statement);
            }
            Skipped::Expr(expr) => {
                self.dead_expressions.push(expr.node_id());
                walker.visit_expr(expr);
            }
        }
        let references = walker.references;
        for id in references {
            self.remove_reference(context, id, ready);
        }
    }
}

/// The position of the parameter that a function such as
/// `function id(value) { return value }` returns.
fn returned_parameter(ast: &Ast<'_>, context: &Context<'_, '_>, callee: Callee) -> Option<usize> {
    let (params, value) = match callee {
        Callee::Function(function) => (
            function.params(ast),
            iife::returned_value(ast, function.body(ast))?,
        ),
        Callee::Arrow(arrow) => (
            arrow.params(ast),
            match ast.arrow_function_body_data(arrow.body(ast)) {
                ArrowFunctionBodyData::Expr(value) => value,
                ArrowFunctionBodyData::FunctionBody(body) => iife::returned_value(ast, body)?,
            },
        ),
    };
    let value = skip_parentheses(ast, value);
    if !matches!(ast.expr_data(value), ExprData::IdentifierReference(_)) {
        return None;
    }
    let semantic = context.semantic;
    let symbol = semantic
        .reference(semantic.reference_of(value.node_id())?)
        .symbol?;
    if context.not_read_only.contains(symbol)
        || context.dynamic.contains(semantic, symbol)
        || semantic.declaration_ids(symbol).len() != 1
    {
        return None;
    }
    params.items(ast).iter().position(|id| {
        matches!(
            ast.formal_parameter_item_data(ast.get_node_in_sub_range(id)),
            FormalParameterItemData::FormalParameter(parameter)
                if parameter.initializer(ast).is_none()
                    && matches!(
                        ast.formal_parameter_pattern_data(parameter.pattern(ast)),
                        FormalParameterPatternData::BindingIdentifier(binding)
                            if semantic.symbol_of(binding.node_id()) == Some(symbol)
                    )
        )
    })
}

/// Whether `statement` holds a function declaration outside the functions
/// in it, which is hoisted out of it. The traversal keeps a branch that
/// holds one. Expressions are not searched: a function declaration in one
/// is in a function or class of its own.
fn hoists_function(ast: &Ast<'_>, statement: Stmt) -> bool {
    let list = |list: SubRange<Stmt>| {
        list.iter()
            .any(|id| hoists_function(ast, ast.get_node_in_sub_range(id)))
    };
    match ast.stmt_data(statement) {
        StmtData::Declaration(declaration) => {
            matches!(ast.decl_data(declaration), DeclData::Function(_))
        }
        StmtData::BlockStatement(block) => list(block.body(ast)),
        StmtData::IfStatement(statement) => {
            hoists_function(ast, statement.consequent(ast))
                || statement
                    .alternate(ast)
                    .is_some_and(|alternate| hoists_function(ast, alternate))
        }
        StmtData::ForStatement(statement) => hoists_function(ast, statement.body(ast)),
        StmtData::ForInStatement(statement) => hoists_function(ast, statement.body(ast)),
        StmtData::ForOfStatement(statement) => hoists_function(ast, statement.body(ast)),
        StmtData::WhileStatement(statement) => hoists_function(ast, statement.body(ast)),
        StmtData::DoWhileStatement(statement) => hoists_function(ast, statement.body(ast)),
        StmtData::LabeledStatement(statement) => hoists_function(ast, statement.body(ast)),
        StmtData::WithStatement(statement) => hoists_function(ast, statement.body(ast)),
        StmtData::TryStatement(statement) => {
            list(statement.block(ast).body(ast))
                || statement
                    .handler(ast)
                    .is_some_and(|handler| list(handler.body(ast).body(ast)))
                || statement
                    .finalizer(ast)
                    .is_some_and(|finalizer| list(finalizer.body(ast)))
        }
        StmtData::SwitchStatement(statement) => statement
            .cases(ast)
            .iter()
            .any(|id| list(ast.get_node_in_sub_range(id).consequent(ast))),
        _ => false,
    }
}

/// Collects the references in skipped code, and records its statements,
/// expressions, and declarators in `dead`. Code recorded by an earlier walk
/// is not walked again.
struct DeadCode<'a, 'b> {
    ast: &'b Ast<'a>,
    semantic: &'b Semantic<'a>,
    dead: &'b mut IdSet<NodeId>,
    references: Vec<ReferenceId>,
}

impl<'a> Visit<'a> for DeadCode<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        if let Some(id) = self.semantic.reference_of(node.node_id()) {
            self.references.push(id);
        }
    }

    #[inline]
    fn visit_jsx_identifier(&mut self, node: JsxIdentifier) {
        if let Some(id) = self.semantic.reference_of(node.node_id()) {
            self.references.push(id);
        }
    }

    #[inline]
    fn visit_export_specifier(&mut self, node: ExportSpecifier) {
        if let Some(local) = node.local(self.ast).as_identifier_name(self.ast)
            && let Some(id) = self.semantic.reference_of(local.node_id())
        {
            self.references.push(id);
        }
    }

    fn visit_stmt(&mut self, node: Stmt) {
        if self.dead.insert(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    fn visit_expr(&mut self, node: Expr) {
        if self.dead.insert(node.node_id()) {
            node.visit_children_with(self);
        }
    }

    fn visit_variable_declarator(&mut self, node: VariableDeclarator) {
        self.dead.insert(node.node_id());
        node.visit_children_with(self);
    }
}

/// Whether `statement` always ends with a `return`, `throw`, `break`, or
/// `continue`, so the statements after it in its list never run: a jump, a
/// block with one, or an `if` statement whose branches both always jump, or
/// whose constant or decided test runs a branch that always jumps; see
/// `Reduction::branches`. A labeled statement can end with a `break` that
/// targets it, so it does not count.
fn always_jumps(
    ast: &Ast<'_>,
    branches: &FxHashMap<NodeId, bool>,
    branches_set: &IdSet<NodeId>,
    statement: Stmt,
) -> bool {
    match ast.stmt_data(statement) {
        StmtData::ReturnStatement(_)
        | StmtData::ThrowStatement(_)
        | StmtData::BreakStatement(_)
        | StmtData::ContinueStatement(_) => true,
        StmtData::BlockStatement(block) => block
            .body(ast)
            .iter()
            .any(|id| always_jumps(ast, branches, branches_set, ast.get_node_in_sub_range(id))),
        StmtData::IfStatement(statement) => {
            let node = statement.node_id();
            if branches_set.contains(node) {
                if branches[&node] {
                    always_jumps(ast, branches, branches_set, statement.consequent(ast))
                } else {
                    statement.alternate(ast).is_some_and(|alternate| {
                        always_jumps(ast, branches, branches_set, alternate)
                    })
                }
            } else {
                // An `if` without an `else` whose test is constant true was already
                // recorded in `branches` by `decide_branches`.
                let Some(alternate) = statement.alternate(ast) else {
                    return false;
                };
                match Value::of(ast, statement.test(ast)).and_then(Value::to_boolean) {
                    Some(true) => {
                        always_jumps(ast, branches, branches_set, statement.consequent(ast))
                    }
                    Some(false) => always_jumps(ast, branches, branches_set, alternate),
                    None => {
                        always_jumps(ast, branches, branches_set, alternate)
                            && always_jumps(ast, branches, branches_set, statement.consequent(ast))
                    }
                }
            }
        }
        StmtData::SwitchStatement(switch) => {
            let Some(disc_val) = Value::of(ast, switch.discriminant(ast)) else {
                return false;
            };
            if disc_val == Value::BigInt {
                return false;
            }
            let cases: Vec<_> = switch
                .cases(ast)
                .iter()
                .map(|id| ast.get_node_in_sub_range(id))
                .collect();
            let mut matched = None;
            let mut default_idx = None;
            for (idx, &case) in cases.iter().enumerate() {
                match case.test(ast) {
                    None => default_idx = Some(idx),
                    Some(test) => {
                        let Some(test_val) = Value::of(ast, test) else {
                            return false;
                        };
                        let Some(eq) = values_strict_eq(disc_val, test_val) else {
                            return false;
                        };
                        if eq {
                            matched = Some(idx);
                            break;
                        }
                    }
                }
            }
            let Some(start) = matched.or(default_idx) else {
                return false;
            };
            for &case in cases.iter().skip(start) {
                for id in case.consequent(ast).iter() {
                    let stmt = ast.get_node_in_sub_range(id);
                    if tails::stmt_has_unlabeled_switch_break(ast, stmt) {
                        return false;
                    }
                    if always_jumps(ast, branches, branches_set, stmt) {
                        return true;
                    }
                }
            }
            false
        }
        _ => false,
    }
}

/// Whether `statement` declares a name that a reference outside the
/// `removed` statements reads or writes, that code outside the program can
/// see, or that dynamic lookup can see.
fn declares_used_outside(
    ast: &Ast<'_>,
    context: &Context<'_, '_>,
    declarations: &Declarations,
    statement: Stmt,
    removed: &IdSet<NodeId>,
) -> bool {
    struct Bindings<'a, 'b> {
        ast: &'b Ast<'a>,
        semantic: &'b Semantic<'a>,
        declarations: &'b Declarations,
        dynamic: &'b DynamicScopes,
        in_function: &'b IdSet<SymbolId>,
        removed: &'b IdSet<NodeId>,
        found: bool,
    }
    impl<'a> Visit<'a> for Bindings<'a, '_> {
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
        fn visit_binding_identifier(&mut self, binding: BindingIdentifier) {
            if self.found {
                return;
            }
            let Some(symbol) = self.semantic.symbol_of(binding.node_id()) else {
                return;
            };
            let flags = self.semantic.symbol_flags(symbol);
            let name = self.semantic.symbol_name(symbol);
            let blocks_annex_b = !flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR)
                && self.declarations.blocks_function(self.ast, name);
            self.found = blocks_annex_b
                || self.dynamic.contains(self.semantic, symbol)
                || !self.in_function.contains(symbol)
                || self
                    .semantic
                    .uses(symbol)
                    .iter()
                    .any(|id| !self.removed.contains(self.semantic.reference(*id).node));
        }
    }
    let mut finder = Bindings {
        ast,
        semantic: context.semantic,
        declarations,
        dynamic: context.dynamic,
        in_function: context.in_function,
        removed,
        found: false,
    };
    statement.visit_with(&mut finder);
    finder.found
}
