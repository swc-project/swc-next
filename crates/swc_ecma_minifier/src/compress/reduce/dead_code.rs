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

use std::cell::RefCell;

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Ast, BindingIdentifier, DeclData, ExportSpecifier, Expr, ExprData, ForStatementInitData,
    IdentifierReference, JsxIdentifier, LogicalOperator, NodeId, NodeKindData, Stmt, StmtData,
    SubRange, SymbolId, UnaryOperator, VariableDeclarator, VariableKind, Visit, VisitWith,
};
use swc_next_ecma_semantic::{ReferenceId, Semantic, SymbolFlags};

use super::{
    Context, Declarations, Reduction, References,
    eval::{Eval, MAX_CALL_CONSTANT_DEPTH, keeps_left},
};
use crate::{
    compress::{
        tails,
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

/// Code that a decided branch skips.
#[derive(Clone, Copy)]
pub(super) enum Skipped {
    Stmt(Stmt),
    Expr(Expr),
}

/// Tracks undecided `LogicalExpression` and `ConditionalExpression` branches
/// within one `decide_branches` round so enclosing expressions and tests
/// (`a || b || c`, `if (a && b)`, `if (!(a && b))`, `if (a ? b : c)`) skip
/// re-evaluating already-undecided subexpressions.
#[derive(Default)]
pub(super) struct BranchCache {
    last_pending: Option<NodeId>,
    last_never: Option<NodeId>,
    pending: IdSet<NodeId>,
    never: IdSet<NodeId>,
    /// The truthiness of logical expressions, or whether it can still become
    /// constant, so nested groups are not walked again for each operator.
    truthiness: RefCell<FxHashMap<NodeId, Result<bool, Undecided>>>,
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
                || !self.resolve_returns(ast, context, declarations, if_start, has_unreachable)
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
        if !recheck_calls && self.decided_with == Some(inputs) && self.recheck_extents.is_empty() {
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
        let mut cache = BranchCache {
            last_pending: None,
            last_never: None,
            pending: IdSet::default(),
            never: if fresh && declarations.branches.len() >= 256 {
                IdSet::with_capacity(ast.node_count())
            } else {
                IdSet::default()
            },
            truthiness: RefCell::default(),
        };
        if fresh {
            let mut pending = Vec::new();
            for &(node, branch_start) in &declarations.branches {
                match self.branch(ast, context, declarations, node, &mut cache) {
                    BranchDecision::Pending => {
                        pending.push((node, branch_start));
                    }
                    BranchDecision::Never => {}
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
                    BranchDecision::Never => {}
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
                    BranchDecision::Never => false,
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
        let decide_test = |expr: Expr, cache: &BranchCache| match eval_test(expr, cache) {
            Ok(test) => Ok((test, false)),
            Err(_) => self
                .truthiness(ast, context, declarations, expr, cache)
                .map(|test| {
                    let keep_test =
                        !context.options.side_effects || !self.expr_is_pure(ast, context, expr);
                    (test, keep_test)
                })
                .map_err(BranchDecision::from),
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
                        let truthiness = match logical.operator(ast) {
                            LogicalOperator::NullishCoalescing => Err(Undecided::Never),
                            _ if !matches!(
                                ast.expr_data(left),
                                ExprData::LogicalExpression(_)
                                    | ExprData::BinaryExpression(_)
                                    | ExprData::UnaryExpression(_)
                                    | ExprData::CallExpression(_)
                            ) =>
                            {
                                Err(Undecided::Never)
                            }
                            operator => self
                                .truthiness(ast, context, declarations, left, cache)
                                .map(|value| value == (operator == LogicalOperator::Or)),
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

    /// The truthiness of `expr`, which can be constant when its value is not:
    /// `a() && false` is falsy, and `a() || true` is truthy.
    fn truthiness(
        &self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        expr: Expr,
        cache: &BranchCache,
    ) -> Result<bool, Undecided> {
        let truthiness = |expr: Expr| self.truthiness(ast, context, declarations, expr, cache);
        let expr = skip_parentheses(ast, expr);
        match ast.expr_data(expr) {
            ExprData::UnaryExpression(unary)
                if unary.operator(ast) == UnaryOperator::LogicalNot =>
            {
                truthiness(unary.argument(ast)).map(|value| !value)
            }
            ExprData::LogicalExpression(logical) => {
                let id = expr.node_id();
                if let Some(&known) = cache.truthiness.borrow().get(&id) {
                    return known;
                }
                let left = logical.left(ast);
                let right = logical.right(ast);
                let result = match logical.operator(ast) {
                    LogicalOperator::NullishCoalescing => {
                        match self.known_value(ast, context, declarations, left, cache) {
                            Eval::Constant(value) => {
                                match keeps_left(LogicalOperator::NullishCoalescing, value) {
                                    Some(false) => truthiness(right),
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
                        match truthiness(right) {
                            Ok(right) if right == decisive => Ok(decisive),
                            right => match (truthiness(left), right) {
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
                cache.truthiness.borrow_mut().insert(id, result);
                result
            }
            _ => match self.known_value(ast, context, declarations, expr, cache) {
                Eval::Constant(value) => value.to_boolean().ok_or(Undecided::Never),
                Eval::Pending => Err(Undecided::Pending),
                Eval::Never => Err(Undecided::Never),
            },
        }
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
        let value = |expr: Expr| match self.eval_branch(ast, context, declarations, expr, cache) {
            Eval::Never => self.returned(ast, context, declarations, expr),
            value => value,
        };
        let expr = skip_parentheses(ast, expr);
        match (value(expr), ast.expr_data(expr)) {
            (Eval::Never, ExprData::BinaryExpression(binary)) if context.options.evaluate => {
                let left = value(skip_parentheses(ast, binary.left(ast)));
                let right = value(skip_parentheses(ast, binary.right(ast)));
                match (left, right) {
                    (Eval::Constant(left), Eval::Constant(right)) => {
                        Value::binary(ast, binary.operator(ast), left, right)
                            .map_or(Eval::Never, Eval::Constant)
                    }
                    (Eval::Never, _) | (_, Eval::Never) => Eval::Never,
                    _ => Eval::Pending,
                }
            }
            (value, _) => value,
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
