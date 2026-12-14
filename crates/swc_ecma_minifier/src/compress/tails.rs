//! Simplifies tail jumps and trailing `switch` cases (`if_return`).
//!
//! Removes redundant trailing `return;`, `continue;`, and last-case `break;`
//! statements, folds early returns or continues into shorter `if` or `return`
//! expressions, and merges adjacent identical `switch` cases.
//!
//! ```js
//! // Before
//! function f(a) {
//!   if (a) return;
//!   work();
//!   return;
//! }
//!
//! // After
//! function f(a) {
//!   a || work();
//! }
//! ```

use swc_next_ecma_ast::{
    Ast, Expr, ExprData, GetSpan, LogicalOperator, NodeId, NodeKindData, Span, Stmt, SubRange,
    SwitchStatement, UnaryOperator, VariableKind,
};

use super::{
    Compressor,
    booleans::{RemovedReads, negate},
    conditionals::{chain, conditional},
    dead_code::is_lexical,
    effects::may_have_side_effects,
    equiv, statements, undefined,
    value::skip_parentheses,
};
use crate::id_set::IdSet;

/// The jump that a body ends with.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Jump {
    /// `return;` in a function body.
    Return,
    /// `continue;` without a label in a loop body.
    Continue,
}

impl Jump {
    /// Whether `statement` is this jump.
    #[inline]
    fn is(self, ast: &Ast<'_>, statement: Stmt) -> bool {
        match (self, ast.kind_data(statement.node_id())) {
            (Self::Return, NodeKindData::ReturnStatement(statement)) => {
                statement.argument(ast).is_none()
            }
            (Self::Continue, NodeKindData::ContinueStatement(statement)) => {
                statement.label(ast).is_none()
            }
            _ => false,
        }
    }
}

impl Compressor {
    /// Removes the jumps that end a body. A trailing jump is removed, and
    /// the statements that follow `if (a) return;` move into
    /// `if (!a) { ... }`, and those that follow
    /// `if (a) { b(); return; }` into its `else` branch, when they declare
    /// no block-scoped names.
    ///
    /// Runs before the body list is compressed. The moved statements are
    /// compressed once, as the body of the new block.
    pub(super) fn compress_tail(
        &mut self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
        jump: Jump,
    ) -> Option<SubRange<Stmt>> {
        if list.is_empty() || !self.list_may_have_tail_work(ast, list, jump) {
            return None;
        }
        let mut statements = std::mem::take(&mut self.function_tail);
        statements.clear();
        let mut changed = self.flatten_held_blocks(ast, list, &mut statements);
        changed |= self.compress_tail_statements(ast, &mut statements, jump, false);
        let body = changed.then(|| statements::replace_list(ast, list, &statements));
        self.function_tail = statements;
        body
    }

    /// Read-only pre-scan for `compress_tail`: returns `false` when `list`
    /// has no tail jump, jump guard, splittable `if`/`else`, or merged block
    /// that `compress_tail` needs to process before `StatementList::compress`.
    fn list_may_have_tail_work(&self, ast: &Ast<'_>, list: SubRange<Stmt>, jump: Jump) -> bool {
        self.list_may_have_tail_work_inner(ast, list, jump, false)
    }

    #[inline(never)]
    fn list_may_have_tail_work_inner(
        &self,
        ast: &Ast<'_>,
        list: SubRange<Stmt>,
        jump: Jump,
        check_return_chain: bool,
    ) -> bool {
        let allow_return_void = jump == Jump::Return && !self.async_generator();
        let blocks = self.options.blocks;
        let conditionals = self.options.conditionals;
        let var_target = if self.options.join_vars {
            match self.var_scopes.last() {
                Some(Some(scope)) => Some(scope.target),
                _ => None,
            }
        } else {
            None
        };
        let mut seen_tail_stmt = false;
        let mut has_lexical_after = false;
        let mut return_chain_count: u8 = if check_return_chain && jump == Jump::Return {
            0
        } else {
            u8::MAX
        };
        for id in list.iter().rev() {
            let stmt = ast.get_node_in_sub_range(id);
            match ast.kind_data(stmt.node_id()) {
                NodeKindData::EmptyStatement(_) if blocks => {}
                NodeKindData::VariableDeclaration(vd) => {
                    let kind = vd.kind(ast);
                    if kind == VariableKind::Var {
                        if let Some(target) = var_target
                            && !vd.declare(ast)
                            && target != Some(vd)
                            && vd
                                .declarators(ast)
                                .iter()
                                .all(|id| ast.get_node_in_sub_range(id).init(ast).is_none())
                        {
                            continue;
                        }
                    } else {
                        has_lexical_after = true;
                    }
                    seen_tail_stmt = true;
                    return_chain_count = u8::MAX;
                }
                NodeKindData::Function(_)
                | NodeKindData::Class(_)
                | NodeKindData::TsFunction(_)
                | NodeKindData::TsTypeAliasDeclaration(_)
                | NodeKindData::TsInterfaceDeclaration(_)
                | NodeKindData::TsEnumDeclaration(_)
                | NodeKindData::TsModuleDeclaration(_)
                | NodeKindData::TsGlobalDeclaration(_)
                | NodeKindData::TsImportEqualsDeclaration(_)
                | NodeKindData::ImportDeclaration(_)
                | NodeKindData::ExportNamedDeclaration(_)
                | NodeKindData::ExportDefaultDeclaration(_)
                | NodeKindData::ExportAllDeclaration(_) => {
                    seen_tail_stmt = true;
                    return_chain_count = u8::MAX;
                    has_lexical_after = true;
                }
                NodeKindData::BlockStatement(block) => {
                    if blocks && !statements::declares_lexical(ast, block) {
                        return true;
                    }
                    if !seen_tail_stmt
                        && !block.body(ast).is_empty()
                        && self.list_may_have_tail_work_inner(ast, block.body(ast), jump, true)
                    {
                        return true;
                    }
                    seen_tail_stmt = true;
                    return_chain_count = u8::MAX;
                }
                NodeKindData::IfStatement(branch) => {
                    let consequent = branch.consequent(ast);
                    if let Some(alternate) = branch.alternate(ast) {
                        if conditionals
                            && (statements::always_jumps(ast, consequent)
                                || statements::always_jumps(ast, alternate))
                        {
                            return true;
                        }
                        if !seen_tail_stmt
                            && (self.stmt_may_have_tail_of(
                                ast,
                                consequent,
                                jump,
                                allow_return_void,
                            ) || self.stmt_may_have_tail_of(
                                ast,
                                alternate,
                                jump,
                                allow_return_void,
                            ))
                        {
                            return true;
                        }
                        seen_tail_stmt = true;
                        return_chain_count = u8::MAX;
                    } else {
                        if !seen_tail_stmt {
                            if self.stmt_may_have_tail_of(ast, consequent, jump, allow_return_void)
                            {
                                return true;
                            }
                        } else if !has_lexical_after
                            && may_be_jump_guard_consequent(
                                ast,
                                consequent,
                                jump,
                                allow_return_void,
                            )
                        {
                            return true;
                        }
                        seen_tail_stmt = true;
                        if return_chain_count != u8::MAX {
                            if matches!(
                                ast.kind_data(consequent.node_id()),
                                NodeKindData::ReturnStatement(ret) if ret.argument(ast).is_some()
                            ) {
                                return_chain_count += 1;
                                if return_chain_count >= 2 {
                                    return true;
                                }
                            } else {
                                return_chain_count = u8::MAX;
                            }
                        }
                    }
                }
                NodeKindData::ReturnStatement(ret) => {
                    if !seen_tail_stmt
                        && jump == Jump::Return
                        && ret
                            .argument(ast)
                            .is_none_or(|arg| allow_return_void && expr_may_return_void(ast, arg))
                    {
                        return true;
                    }
                    seen_tail_stmt = true;
                    return_chain_count = u8::MAX;
                }
                NodeKindData::ContinueStatement(cont) => {
                    if !seen_tail_stmt && jump == Jump::Continue && cont.label(ast).is_none() {
                        return true;
                    }
                    seen_tail_stmt = true;
                    return_chain_count = u8::MAX;
                }
                NodeKindData::ExpressionStatement(_) => {
                    seen_tail_stmt = true;
                    if return_chain_count != 0 {
                        return_chain_count = u8::MAX;
                    }
                }
                NodeKindData::LabeledStatement(_) => {
                    seen_tail_stmt = true;
                    return_chain_count = u8::MAX;
                    if is_lexical(ast, stmt) {
                        has_lexical_after = true;
                    }
                }
                _ => {
                    seen_tail_stmt = true;
                    return_chain_count = u8::MAX;
                }
            }
        }
        false
    }

    /// Read-only pre-check for `tail_of(ast, stmt, jump)`.
    fn stmt_may_have_tail_of(
        &self,
        ast: &Ast<'_>,
        stmt: Stmt,
        jump: Jump,
        allow_return_void: bool,
    ) -> bool {
        match ast.kind_data(stmt.node_id()) {
            NodeKindData::ReturnStatement(ret) => {
                jump == Jump::Return
                    && ret
                        .argument(ast)
                        .is_none_or(|arg| allow_return_void && expr_may_return_void(ast, arg))
            }
            NodeKindData::ContinueStatement(cont) => {
                jump == Jump::Continue && cont.label(ast).is_none()
            }
            NodeKindData::BlockStatement(block) => {
                let body = block.body(ast);
                !body.is_empty() && self.list_may_have_tail_work_inner(ast, body, jump, true)
            }
            NodeKindData::IfStatement(branch) => {
                self.stmt_may_have_tail_of(ast, branch.consequent(ast), jump, allow_return_void)
                    || branch.alternate(ast).is_some_and(|alt| {
                        self.stmt_may_have_tail_of(ast, alt, jump, allow_return_void)
                    })
            }
            _ => false,
        }
    }

    /// Rewrites the body of a loop that `exit_stmt` leaves; see
    /// `compress_tail`.
    pub(super) fn compress_loop_tail(&mut self, ast: &mut Ast<'_>, node: Stmt) {
        let data = ast.kind_data(node.node_id());
        let body = match data {
            NodeKindData::WhileStatement(statement) => statement.body(ast),
            NodeKindData::DoWhileStatement(statement) => statement.body(ast),
            NodeKindData::ForStatement(statement) => statement.body(ast),
            NodeKindData::ForInStatement(statement) => statement.body(ast),
            NodeKindData::ForOfStatement(statement) => statement.body(ast),
            _ => return,
        };
        let replacement = if let NodeKindData::BlockStatement(block) = ast.kind_data(body.node_id())
        {
            let Some(list) = self.compress_tail(ast, block.body(ast), Jump::Continue) else {
                return;
            };
            block.set_body(ast, list);
            // `compress_bodies` compresses a held block; any other block was
            // compressed when the traversal left it.
            if !self.options.blocks || statements::declares_lexical(ast, block) {
                self.compress_held_list(ast, block);
            }
            return;
        } else {
            let Some(replacement) = self.tail_of(ast, body, Jump::Continue) else {
                return;
            };
            replacement
        };
        match data {
            NodeKindData::WhileStatement(statement) => statement.set_body(ast, replacement),
            NodeKindData::DoWhileStatement(statement) => statement.set_body(ast, replacement),
            NodeKindData::ForStatement(statement) => statement.set_body(ast, replacement),
            NodeKindData::ForInStatement(statement) => statement.set_body(ast, replacement),
            NodeKindData::ForOfStatement(statement) => statement.set_body(ast, replacement),
            _ => {}
        }
    }

    /// Rewrites `statements`, which end a body that `jump` ends. Returns
    /// whether a statement changed.
    fn compress_tail_statements(
        &mut self,
        ast: &mut Ast<'_>,
        statements: &mut Vec<Stmt>,
        jump: Jump,
        check_return_chain: bool,
    ) -> bool {
        let mut changed = false;
        if let Some(&last) = statements.last()
            && jump.is(ast, last)
        {
            statements.pop();
            changed = true;
        }
        if let Some(&last) = statements.last()
            && let Some(replacement) = self.tail_of(ast, last, jump)
        {
            *statements.last_mut().unwrap() = replacement;
            changed = true;
        }
        let allow_return_void = jump == Jump::Return && !self.async_generator();
        let mut index = statements.len();
        while index > 0 {
            index -= 1;
            let Some((test, mut body)) =
                jump_guard(ast, statements[index], jump, allow_return_void)
            else {
                continue;
            };
            let tail = &statements[index + 1..];
            if tail.iter().any(|statement| is_lexical(ast, *statement)) {
                continue;
            }
            let tail = (!tail.is_empty()).then(|| tail.to_vec());
            let end = statements[index].span(ast).end;
            let replacement = if body.is_empty() {
                // Consecutive guards join their tests, so the tail is
                // rebuilt once for all of them.
                let (span, test) = if index > 0
                    && let Some(prev_test) = empty_jump_guard(ast, statements[index - 1], jump)
                {
                    let mut tests = vec![test, prev_test];
                    index -= 1;
                    while index > 0
                        && let Some(prev_test) = empty_jump_guard(ast, statements[index - 1], jump)
                    {
                        tests.push(prev_test);
                        index -= 1;
                    }
                    let span = Span::new(statements[index].span(ast).start, end);
                    let test = tests
                        .into_iter()
                        .rev()
                        .reduce(|left, right| chain(ast, span, left, right, LogicalOperator::Or))
                        .unwrap();
                    (span, test)
                } else {
                    (Span::new(statements[index].span(ast).start, end), test)
                };
                match tail {
                    None => {
                        let body = ast.stmt_empty_statement(span);
                        ast.stmt_if_statement(span, test, body, None)
                    }
                    Some(tail) => {
                        let body = self.new_block(ast, span, &tail, jump);
                        let test = negate(ast, test, true);
                        ast.stmt_if_statement(span, test, body, None)
                    }
                }
            } else {
                let span = Span::new(statements[index].span(ast).start, end);
                // The statements before the jump end the body too.
                self.compress_tail_statements(ast, &mut body, jump, false);
                let consequent = self.new_block(ast, span, &body, jump);
                let alternate = tail.map(|tail| self.new_block(ast, span, &tail, jump));
                let statement = ast.if_statement(span, test, consequent, alternate);
                statements::unwrap_if(ast, statement);
                Stmt::IfStatement(statement)
            };
            let replacement = self.compress_built_if(ast, replacement);
            statements.truncate(index);
            statements.push(replacement);
            changed = true;
        }
        // `join_tail_returns` joins them once the list is compressed.
        if check_return_chain && jump == Jump::Return && return_chain(ast, statements).is_some() {
            changed = true;
        }
        changed
    }

    /// Rewrites a statement that ends a body that `jump` ends. Returns
    /// `None` when nothing changes.
    fn tail_of(&mut self, ast: &mut Ast<'_>, statement: Stmt, jump: Jump) -> Option<Stmt> {
        let span = statement.span(ast);
        match ast.kind_data(statement.node_id()) {
            _ if jump.is(ast, statement) => Some(ast.stmt_empty_statement(span)),
            NodeKindData::ReturnStatement(ret)
                if jump == Jump::Return
                    && !self.async_generator()
                    && let Some(arg) = ret.argument(ast)
                    && let Some(expr) = strip_trailing_void(ast, arg) =>
            {
                let stmt = ast.stmt_expression_statement(span, expr);
                Some(if self.options.side_effects || self.options.negate_iife {
                    self.drop_statement_values(ast, stmt).unwrap_or(stmt)
                } else {
                    stmt
                })
            }
            NodeKindData::BlockStatement(block) => {
                let body = block.body(ast);
                if body.is_empty() || !self.list_may_have_tail_work_inner(ast, body, jump, true) {
                    return None;
                }
                let mut statements = Vec::new();
                self.flatten_held_blocks(ast, body, &mut statements);
                if !self.compress_tail_statements(ast, &mut statements, jump, true) {
                    return None;
                }
                Some(self.new_block(ast, span, &statements, jump))
            }
            NodeKindData::IfStatement(branch) => {
                let consequent = self.tail_of(ast, branch.consequent(ast), jump);
                let alternate = branch
                    .alternate(ast)
                    .and_then(|alternate| self.tail_of(ast, alternate, jump));
                if consequent.is_none() && alternate.is_none() {
                    return None;
                }
                let test = branch.test(ast);
                let consequent = consequent.unwrap_or_else(|| branch.consequent(ast));
                let alternate = alternate.or_else(|| branch.alternate(ast));
                let statement = ast.if_statement(span, test, consequent, alternate);
                statements::unwrap_if(ast, statement);
                Some(self.compress_built_if(ast, Stmt::IfStatement(statement)))
            }
            _ => None,
        }
    }

    /// Builds a compressed block of `statements`, which end a body that
    /// `jump` ends, or its only statement.
    fn new_block(
        &mut self,
        ast: &mut Ast<'_>,
        span: Span,
        statements: &[Stmt],
        jump: Jump,
    ) -> Stmt {
        let body = ast.add_sub_range(statements.iter().copied());
        let block = ast.block_statement(span, body);
        self.compress_held_list(ast, block);
        if jump == Jump::Return {
            let mut removed = self.removed_reads.borrow().len();
            if let Some(body) = self.join_tail_returns(ast, block.body(ast)) {
                block.set_body(ast, body);
            }
            // The joined returns can leave one read of a value that moves.
            while let Some(body) = self.collapse_again(ast, block.body(ast), false, removed) {
                block.set_body(ast, body);
                removed = self.removed_reads.borrow().len();
                self.compress_held_list(ast, block);
                if let Some(body) = self.join_tail_returns(ast, block.body(ast)) {
                    block.set_body(ast, body);
                }
            }
        }
        statements::unwrap_block(ast, Stmt::BlockStatement(block))
    }

    /// Joins the two or more `if (a) return b;` statements and the
    /// expression statements that end a compressed function body, or a list
    /// at its end, into one `return a ? b : ... : void c();`. A function that
    /// ends returns `undefined` too, but not an async generator; see
    /// `Compressor::async_generator`. One `if` statement is shorter than the
    /// joined form.
    pub(super) fn join_tail_returns(
        &self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
    ) -> Option<SubRange<Stmt>> {
        if self.async_generator() || list.len() < 2 {
            return None;
        }
        let (effects, start) = return_chain_range(ast, list)?;
        let mut statements: Vec<_> = list
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .collect();
        let last = *statements.last()?;
        let span = Span::new(statements[start].span(ast).start, last.span(ast).end);
        let mut value = if effects == 0 {
            undefined(ast, last.span(ast))
        } else {
            let mut expressions = Vec::new();
            for statement in statements.drain(statements.len() - effects..) {
                if let NodeKindData::ExpressionStatement(statement) =
                    ast.kind_data(statement.node_id())
                {
                    statements::push_expressions(ast, statement.expression(ast), &mut expressions);
                }
            }
            let effects = statements::sequence(ast, &expressions);
            let span = effects.span(ast);
            Expr::UnaryExpression(ast.unary_expression(span, effects, UnaryOperator::Void))
        };
        let branches = self.branches();
        for statement in statements.drain(start..).rev().collect::<Vec<_>>() {
            let NodeKindData::IfStatement(branch) = ast.kind_data(statement.node_id()) else {
                unreachable!();
            };
            let NodeKindData::ReturnStatement(returned) =
                ast.kind_data(branch.consequent(ast).node_id())
            else {
                unreachable!();
            };
            let test = branch.test(ast);
            let consequent = returned.argument(ast)?;
            value = conditional(ast, branches, span, test, consequent, value, false);
        }
        statements.push(ast.stmt_return_statement(span, Some(value)));
        Some(statements::replace_list(ast, list, &statements))
    }

    /// Compresses the list of a block that no exit hook compresses.
    fn compress_held_list(&mut self, ast: &mut Ast<'_>, block: swc_next_ecma_ast::BlockStatement) {
        if let Some(body) = self.compress_list(ast, block.body(ast)) {
            block.set_body(ast, body);
        }
    }

    /// Compresses an `if` statement that a rewrite built from final
    /// statements, as `exit_stmt` would.
    fn compress_built_if(&mut self, ast: &mut Ast<'_>, statement: Stmt) -> Stmt {
        let statement = if self.options.conditionals {
            self.compress_if(ast, statement).unwrap_or(statement)
        } else {
            statement
        };
        if self.options.side_effects || self.options.negate_iife {
            self.drop_statement_values(ast, statement)
                .unwrap_or(statement)
        } else {
            statement
        }
    }

    /// Appends the statements of `list` to `statements`, with the
    /// statements of blocks that the list would merge in their place. An
    /// `if` statement with a branch that always jumps is split in two; see
    /// `statements::split_jump_else_if`.
    ///
    /// Empty statements, such as removed declarations, and `var` statements
    /// without initializers that the list would remove are removed here, so
    /// a jump before them still ends the body. Returns whether a statement
    /// was split or removed.
    fn flatten_held_blocks(
        &mut self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
        statements: &mut Vec<Stmt>,
    ) -> bool {
        let mut changed = false;
        for id in list.iter() {
            let statement = ast.get_node_in_sub_range(id);
            changed |= self.flatten_statement(ast, statement, statements);
        }
        changed
    }

    fn flatten_statement(
        &mut self,
        ast: &mut Ast<'_>,
        statement: Stmt,
        statements: &mut Vec<Stmt>,
    ) -> bool {
        match ast.kind_data(statement.node_id()) {
            NodeKindData::BlockStatement(block)
                if self.options.blocks && !statements::declares_lexical(ast, block) =>
            {
                self.flatten_held_blocks(ast, block.body(ast), statements)
            }
            NodeKindData::IfStatement(branch)
                if self.options.conditionals
                    && branch.alternate(ast).is_some()
                    && let Some((first, rest)) =
                        statements::split_jump_else_if(ast, statement, branch) =>
            {
                statements.push(first);
                self.flatten_statement(ast, rest, statements);
                true
            }
            NodeKindData::EmptyStatement(_) if self.options.blocks => true,
            NodeKindData::VariableDeclaration(declaration)
                if self.hoist_uninitialized_decl(ast, declaration) =>
            {
                true
            }
            _ => {
                statements.push(statement);
                false
            }
        }
    }
}

/// Whether `expr` may strip a trailing `void` in `return_void_expr`.
#[inline]
fn expr_may_return_void(ast: &Ast<'_>, arg: Expr) -> bool {
    matches!(
        ast.expr_data(arg),
        ExprData::SequenceExpression(_) | ExprData::ParenthesizedExpression(_)
    ) || matches!(
        ast.expr_data(arg),
        ExprData::UnaryExpression(unary) if unary.operator(ast) == UnaryOperator::Void
    )
}

/// Whether `consequent` of an `if` without `else` can match `jump_guard`.
#[inline]
fn may_be_jump_guard_consequent(
    ast: &Ast<'_>,
    consequent: Stmt,
    jump: Jump,
    allow_return_void: bool,
) -> bool {
    let guard_stmt = match ast.kind_data(consequent.node_id()) {
        NodeKindData::BlockStatement(block) => block
            .body(ast)
            .iter()
            .next_back()
            .map(|id| ast.get_node_in_sub_range(id)),
        _ => Some(consequent),
    };
    guard_stmt.is_some_and(|s| may_be_tail_jump(ast, s, jump, allow_return_void))
}

/// Returns the test of `if (test) jump;` or `if (test) { jump; }` (empty
/// guard body) without allocating a `Vec`.
#[inline]
fn empty_jump_guard(ast: &Ast<'_>, statement: Stmt, jump: Jump) -> Option<Expr> {
    let NodeKindData::IfStatement(branch) = ast.kind_data(statement.node_id()) else {
        return None;
    };
    if branch.alternate(ast).is_some() {
        return None;
    }
    let consequent = branch.consequent(ast);
    if jump.is(ast, consequent) {
        return Some(branch.test(ast));
    }
    let NodeKindData::BlockStatement(block) = ast.kind_data(consequent.node_id()) else {
        return None;
    };
    let list = block.body(ast);
    if list.len() == 1 && jump.is(ast, ast.get_node_in_sub_range(list.first().unwrap())) {
        return Some(branch.test(ast));
    }
    None
}

/// Whether `stmt` can be removed or rewritten as a tail jump (`return;`,
/// `return void ...;`, or unlabeled `continue;`).
#[inline]
fn may_be_tail_jump(ast: &Ast<'_>, stmt: Stmt, jump: Jump, allow_return_void: bool) -> bool {
    match (jump, ast.kind_data(stmt.node_id())) {
        (Jump::Return, NodeKindData::ReturnStatement(ret)) => ret
            .argument(ast)
            .is_none_or(|arg| allow_return_void && expr_may_return_void(ast, arg)),
        (Jump::Continue, NodeKindData::ContinueStatement(cont)) => cont.label(ast).is_none(),
        _ => false,
    }
}

/// Whether `statement` is `if (a) return b;` with a return value and no `else`.
#[inline]
fn is_if_return_value(ast: &Ast<'_>, statement: Stmt) -> bool {
    matches!(ast.kind_data(statement.node_id()), NodeKindData::IfStatement(branch)
        if branch.alternate(ast).is_none()
            && matches!(ast.kind_data(branch.consequent(ast).node_id()),
                NodeKindData::ReturnStatement(statement) if statement.argument(ast).is_some()))
}

/// The number of expression statements that end `statements`, and the
/// start of the two or more `if (a) return b;` statements before them.
fn return_chain(ast: &Ast<'_>, statements: &[Stmt]) -> Option<(usize, usize)> {
    let effects = statements
        .iter()
        .rev()
        .take_while(|statement| {
            matches!(
                ast.kind_data(statement.node_id()),
                NodeKindData::ExpressionStatement(_)
            )
        })
        .count();
    let end = statements.len() - effects;
    let returns = statements[..end]
        .iter()
        .rev()
        .take_while(|statement| is_if_return_value(ast, **statement))
        .count();
    (returns >= 2).then_some((effects, end - returns))
}

/// Like `return_chain`, scanning `list` directly without allocating a `Vec`.
fn return_chain_range(ast: &Ast<'_>, list: SubRange<Stmt>) -> Option<(usize, usize)> {
    let mut rev = list.iter().rev();
    let mut effects = 0usize;
    let mut returns = 0usize;
    for id in &mut rev {
        let statement = ast.get_node_in_sub_range(id);
        if matches!(
            ast.kind_data(statement.node_id()),
            NodeKindData::ExpressionStatement(_)
        ) {
            effects += 1;
        } else if is_if_return_value(ast, statement) {
            returns = 1;
            break;
        } else {
            return None;
        }
    }
    if returns == 0 {
        return None;
    }
    for id in rev {
        let statement = ast.get_node_in_sub_range(id);
        if is_if_return_value(ast, statement) {
            returns += 1;
        } else {
            break;
        }
    }
    (returns >= 2).then_some((effects, list.len() - effects - returns))
}

/// Extracts `expr` from `return void expr;`, or `a, expr` from
/// `return a, void expr;` (including nested parenthesized sequences).
fn return_void_expr(ast: &mut Ast<'_>, statement: Stmt) -> Option<Expr> {
    let NodeKindData::ReturnStatement(ret) = ast.kind_data(statement.node_id()) else {
        return None;
    };
    strip_trailing_void(ast, ret.argument(ast)?)
}

fn strip_trailing_void(ast: &mut Ast<'_>, expr: Expr) -> Option<Expr> {
    let inner = skip_parentheses(ast, expr);
    if let ExprData::UnaryExpression(unary) = ast.expr_data(inner)
        && unary.operator(ast) == UnaryOperator::Void
    {
        return Some(unary.argument(ast));
    }
    if let ExprData::SequenceExpression(seq) = ast.expr_data(inner) {
        let exprs = seq.expressions(ast);
        let last = ast.get_node_in_sub_range(exprs.iter().next_back()?);
        let stripped_last = strip_trailing_void(ast, last)?;
        let mut items = Vec::with_capacity(exprs.len());
        let last_idx = exprs.len() - 1;
        for (i, id) in exprs.iter().enumerate() {
            let item = if i == last_idx {
                stripped_last
            } else {
                ast.get_node_in_sub_range(id)
            };
            statements::push_expressions(ast, item, &mut items);
        }
        return Some(statements::sequence(ast, &items));
    }
    None
}

/// The test of `if (test) jump;`, `if (test) return void expr;`, or
/// `if (test) { a(); jump; }` with the statements before the jump.
#[inline(never)]
fn jump_guard(
    ast: &mut Ast<'_>,
    statement: Stmt,
    jump: Jump,
    allow_return_void: bool,
) -> Option<(Expr, Vec<Stmt>)> {
    let NodeKindData::IfStatement(branch) = ast.kind_data(statement.node_id()) else {
        return None;
    };
    if branch.alternate(ast).is_some() {
        return None;
    }
    let consequent = branch.consequent(ast);
    if jump.is(ast, consequent) {
        return Some((branch.test(ast), Vec::new()));
    }
    if allow_return_void && let Some(expr) = return_void_expr(ast, consequent) {
        let stmt = ast.stmt_expression_statement(consequent.span(ast), expr);
        return Some((branch.test(ast), vec![stmt]));
    }
    let NodeKindData::BlockStatement(block) = ast.kind_data(consequent.node_id()) else {
        return None;
    };
    let list = block.body(ast);
    let last = ast.get_node_in_sub_range(list.iter().next_back()?);
    // Most blocks do not end with the jump.
    if jump.is(ast, last) {
        let mut body: Vec<_> = list
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .collect();
        body.pop();
        return Some((branch.test(ast), body));
    }
    if allow_return_void && let Some(expr) = return_void_expr(ast, last) {
        let mut body: Vec<_> = list
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .collect();
        *body.last_mut().unwrap() = ast.stmt_expression_statement(last.span(ast), expr);
        return Some((branch.test(ast), body));
    }
    None
}

/// Removes trailing empty `default:` clauses, trailing empty pure `case expr:`
/// clauses, and pure empty `case expr:` clauses immediately before a trailing
/// `default:` clause.
pub(super) fn trim_trailing_empty_cases(
    ast: &mut Ast<'_>,
    statement: SwitchStatement,
    local_references: &IdSet<NodeId>,
    removed_reads: &mut RemovedReads,
) -> bool {
    let cases = statement.cases(ast);
    let len = cases.len();
    let Some(last) = len.checked_sub(1).and_then(|i| cases.get_node(ast, i)) else {
        return false;
    };
    let can_trim = if last.consequent(ast).is_empty() {
        last.test(ast)
            .is_none_or(|test| !may_have_side_effects(ast, test))
    } else if len >= 2 && last.test(ast).is_none() {
        let prev = cases.get_node(ast, len - 2).unwrap();
        prev.consequent(ast).is_empty()
            && prev
                .test(ast)
                .is_some_and(|test| !may_have_side_effects(ast, test))
    } else {
        false
    };
    if !can_trim {
        return false;
    }
    let mut kept: Vec<_> = cases
        .iter()
        .map(|id| ast.get_node_in_sub_range(id))
        .collect();
    let orig_len = kept.len();
    while let Some(&last) = kept.last() {
        if !last.consequent(ast).is_empty() {
            break;
        }
        match last.test(ast) {
            None => {
                kept.pop();
            }
            Some(test) if !may_have_side_effects(ast, test) => {
                // Keep a trailing empty case when an earlier `default:` reaches
                // statements: matching this case bypasses that `default:`.
                let bypasses_default = kept[..kept.len() - 1]
                    .iter()
                    .position(|c| c.test(ast).is_none())
                    .is_some_and(|idx| {
                        kept[idx..kept.len() - 1]
                            .iter()
                            .any(|c| !c.consequent(ast).is_empty())
                    });
                if bypasses_default {
                    break;
                }
                equiv::record_removed_expr_reads(ast, test, local_references, removed_reads);
                kept.pop();
            }
            Some(_) => break,
        }
    }
    // If the last remaining clause is `default:`, drop empty pure `case expr:`
    // clauses immediately preceding it since they fall through directly to it
    // and no later `case` can match `expr`.
    if kept.len() >= 2 && kept.last().is_some_and(|c| c.test(ast).is_none()) {
        let default_case = kept.pop().unwrap();
        while let Some(&prev) = kept.last() {
            if !prev.consequent(ast).is_empty() {
                break;
            }
            let Some(test) = prev.test(ast) else {
                break;
            };
            if may_have_side_effects(ast, test) {
                break;
            }
            equiv::record_removed_expr_reads(ast, test, local_references, removed_reads);
            kept.pop();
        }
        kept.push(default_case);
    }
    if kept.len() != orig_len {
        let range = ast.add_sub_range(kept);
        statement.set_cases(ast, range);
        return true;
    }
    false
}

/// Whether any statement in `statements` contains an unlabeled `break;`
/// targeting an enclosing `switch` (ignoring breaks inside nested loops or
/// switches).
pub(super) fn has_unlabeled_switch_break(ast: &Ast<'_>, statements: SubRange<Stmt>) -> bool {
    statements
        .iter()
        .any(|id| stmt_has_unlabeled_switch_break(ast, ast.get_node_in_sub_range(id)))
}

pub(super) fn stmt_has_unlabeled_switch_break(ast: &Ast<'_>, statement: Stmt) -> bool {
    match ast.kind_data(statement.node_id()) {
        NodeKindData::BreakStatement(stmt) => stmt.label(ast).is_none(),
        NodeKindData::BlockStatement(block) => has_unlabeled_switch_break(ast, block.body(ast)),
        NodeKindData::IfStatement(stmt) => {
            stmt_has_unlabeled_switch_break(ast, stmt.consequent(ast))
                || stmt
                    .alternate(ast)
                    .is_some_and(|alt| stmt_has_unlabeled_switch_break(ast, alt))
        }
        NodeKindData::LabeledStatement(stmt) => {
            stmt_has_unlabeled_switch_break(ast, stmt.body(ast))
        }
        NodeKindData::WithStatement(stmt) => stmt_has_unlabeled_switch_break(ast, stmt.body(ast)),
        NodeKindData::TryStatement(stmt) => {
            has_unlabeled_switch_break(ast, stmt.block(ast).body(ast))
                || stmt
                    .handler(ast)
                    .is_some_and(|h| has_unlabeled_switch_break(ast, h.body(ast).body(ast)))
                || stmt
                    .finalizer(ast)
                    .is_some_and(|f| has_unlabeled_switch_break(ast, f.body(ast)))
        }
        // Nested loops, switches, functions, and classes own their own breaks.
        _ => false,
    }
}

/// Whether `statements` contains any `var` or `function` declaration that
/// could hoist into the enclosing function scope.
pub(super) fn has_hoisted_decls(ast: &Ast<'_>, statements: SubRange<Stmt>) -> bool {
    statements
        .iter()
        .any(|id| stmt_has_hoisted_decls(ast, ast.get_node_in_sub_range(id)))
}

fn stmt_has_hoisted_decls(ast: &Ast<'_>, statement: Stmt) -> bool {
    match ast.kind_data(statement.node_id()) {
        NodeKindData::VariableDeclaration(vd) => vd.kind(ast) == VariableKind::Var,
        NodeKindData::Function(_) => true,
        NodeKindData::BlockStatement(block) => has_hoisted_decls(ast, block.body(ast)),
        NodeKindData::IfStatement(stmt) => {
            stmt_has_hoisted_decls(ast, stmt.consequent(ast))
                || stmt
                    .alternate(ast)
                    .is_some_and(|alt| stmt_has_hoisted_decls(ast, alt))
        }
        NodeKindData::LabeledStatement(stmt) => stmt_has_hoisted_decls(ast, stmt.body(ast)),
        NodeKindData::WithStatement(stmt) => stmt_has_hoisted_decls(ast, stmt.body(ast)),
        NodeKindData::WhileStatement(stmt) => stmt_has_hoisted_decls(ast, stmt.body(ast)),
        NodeKindData::DoWhileStatement(stmt) => stmt_has_hoisted_decls(ast, stmt.body(ast)),
        NodeKindData::ForStatement(stmt) => {
            stmt.init(ast).is_some_and(|init| {
                matches!(
                    ast.for_statement_init_data(init),
                    swc_next_ecma_ast::ForStatementInitData::VariableDeclaration(vd)
                        if vd.kind(ast) == VariableKind::Var
                )
            }) || stmt_has_hoisted_decls(ast, stmt.body(ast))
        }
        NodeKindData::ForInStatement(stmt) => {
            matches!(
                ast.for_statement_left_data(stmt.left(ast)),
                swc_next_ecma_ast::ForStatementLeftData::VariableDeclaration(vd)
                    if vd.kind(ast) == VariableKind::Var
            ) || stmt_has_hoisted_decls(ast, stmt.body(ast))
        }
        NodeKindData::ForOfStatement(stmt) => {
            matches!(
                ast.for_statement_left_data(stmt.left(ast)),
                swc_next_ecma_ast::ForStatementLeftData::VariableDeclaration(vd)
                    if vd.kind(ast) == VariableKind::Var
            ) || stmt_has_hoisted_decls(ast, stmt.body(ast))
        }
        NodeKindData::SwitchStatement(stmt) => stmt.cases(ast).iter().any(|id| {
            let case = ast.get_node_in_sub_range(id);
            has_hoisted_decls(ast, case.consequent(ast))
        }),
        NodeKindData::TryStatement(stmt) => {
            has_hoisted_decls(ast, stmt.block(ast).body(ast))
                || stmt
                    .handler(ast)
                    .is_some_and(|h| has_hoisted_decls(ast, h.body(ast).body(ast)))
                || stmt
                    .finalizer(ast)
                    .is_some_and(|f| has_hoisted_decls(ast, f.body(ast)))
        }
        _ => false,
    }
}

/// Removes a `break;` without a label that ends the last case of a switch
/// statement, which leaves the statement either way.
pub(super) fn trim_switch_break(ast: &mut Ast<'_>, node: Stmt) -> bool {
    let NodeKindData::SwitchStatement(statement) = ast.kind_data(node.node_id()) else {
        return false;
    };
    let cases = statement.cases(ast);
    let Some(case) = cases
        .len()
        .checked_sub(1)
        .and_then(|last| cases.get_node(ast, last))
    else {
        return false;
    };
    let consequent = case.consequent(ast);
    let Some(last) = consequent.len().checked_sub(1) else {
        return false;
    };
    if !consequent
        .get_node(ast, last)
        .is_some_and(|statement| is_unlabeled_break(ast, statement))
    {
        return false;
    }
    let kept: Vec<_> = consequent
        .iter()
        .take(last)
        .map(|id| ast.get_node_in_sub_range(id))
        .collect();
    let kept = ast.add_sub_range(kept);
    case.set_consequent(ast, kept);
    true
}

/// Shares identical terminating bodies across adjacent `switch` cases by
/// clearing the earlier case's consequent so it falls through into the next.
/// Returns whether any case changed.
///
/// Falling through an intervening `case expr:` does not evaluate `expr` in
/// ECMAScript, and `equiv::stmt_ranges_eq` rejects declarations and inner scopes so
/// hoisted bindings are never dropped.
pub(super) fn merge_switch_cases(
    ast: &mut Ast<'_>,
    node: Stmt,
    local_references: &IdSet<NodeId>,
    removed_reads: &mut RemovedReads,
) -> bool {
    let NodeKindData::SwitchStatement(statement) = ast.kind_data(node.node_id()) else {
        return false;
    };
    let cases = statement.cases(ast);
    let len = cases.len();
    if len < 2 {
        return false;
    }
    let mut changed = false;
    for i in 0..len - 1 {
        let curr_case = cases.get_node(ast, i).unwrap();
        let curr = curr_case.consequent(ast);
        if curr.is_empty() {
            continue;
        }
        let Some(last_stmt) = curr.get_node(ast, curr.len() - 1) else {
            continue;
        };
        if !statements::always_jumps(ast, last_stmt) {
            continue;
        }
        // Skip empty fallthrough cases to find the body `cases[i]` would execute
        // if cleared.
        let mut next_idx = i + 1;
        while next_idx + 1 < len
            && cases
                .get_node(ast, next_idx)
                .unwrap()
                .consequent(ast)
                .is_empty()
        {
            next_idx += 1;
        }
        let next = cases.get_node(ast, next_idx).unwrap().consequent(ast);
        let next_is_last = next_idx == len - 1;
        let curr_ends_unlabeled_break = is_unlabeled_break(ast, last_stmt);
        // When `next` is the last case, `trim_switch_break` has already removed
        // its trailing unlabeled `break;`, so compare ignoring a trailing
        // unlabeled `break;` on `curr`.
        let curr_len = if next_is_last
            && curr_ends_unlabeled_break
            && !next
                .len()
                .checked_sub(1)
                .and_then(|last| next.get_node(ast, last))
                .is_some_and(|stmt| is_unlabeled_break(ast, stmt))
        {
            curr.len() - 1
        } else {
            curr.len()
        };
        if curr_len != next.len() {
            continue;
        }
        if !equiv::stmt_ranges_eq(ast, curr, curr_len, next) {
            continue;
        }
        equiv::record_removed_stmt_range_reads(
            ast,
            curr,
            curr_len,
            local_references,
            removed_reads,
        );
        let empty = ast.add_sub_range(std::iter::empty::<Stmt>());
        curr_case.set_consequent(ast, empty);
        changed = true;
    }
    changed
}

pub(super) fn is_unlabeled_break(ast: &Ast<'_>, statement: Stmt) -> bool {
    matches!(
        ast.kind_data(statement.node_id()),
        NodeKindData::BreakStatement(statement) if statement.label(ast).is_none()
    )
}

#[cfg(test)]
mod tests {
    use super::super::tests::{minify_no_mangle, minify_stable, no_mangle};

    #[test]
    fn switch_case_sharing() {
        let output = minify_no_mangle(
            "function f(x){switch(x){case 1:return call();case 2:return call();case 3:return 0}}",
        );
        assert_eq!(
            output,
            "function f(x){switch(x){case 1:case 2:return call();case 3:return 0}}"
        );

        let output = minify_no_mangle(
            "function f(x){switch(x){case 1:return call();case 2:return call();case 3:return call();case 4:return 0}}",
        );
        assert_eq!(
            output,
            "function f(x){switch(x){case 1:case 2:case 3:return call();case 4:return 0}}"
        );

        let output = minify_no_mangle("function f(x){switch(x){case 1:a();case 2:a();return 1}}");
        assert_eq!(
            output,
            "function f(x){switch(x){case 1:a();case 2:return a(),1}}"
        );

        let output = minify_no_mangle(
            "function f(x){switch(x){case 1:return call();case side():return call();case 3:return 0}}",
        );
        assert_eq!(
            output,
            "function f(x){switch(x){case 1:case side():return call();case 3:return 0}}"
        );

        let output = minify_no_mangle(
            "function f(x){switch(x){case 1:var a=1;return a;case 2:var a=1;return a}}",
        );
        assert_eq!(
            output,
            "function f(x){switch(x){case 1:var a=1;return a;case 2:var a=1;return a}}"
        );

        let output =
            minify_no_mangle("function f(x){switch(x){case 1:a();break;case 2:a();break}}");
        assert_eq!(output, "function f(x){x!==1&&x!==2||a()}");

        let output = minify_no_mangle(
            "function f(x){L:for(;;)switch(x){case 1:a();break L;case 2:a();break}}",
        );
        assert_eq!(
            output,
            "function f(x){L:for(;;)switch(x){case 1:a();break L;case 2:a()}}"
        );

        let output = minify_no_mangle(
            "function f(x){let a=[];switch(x){case 1:return a;case 2:return a;case 3:return 0}}",
        );
        assert_eq!(
            output,
            "function f(x){let a=[];switch(x){case 1:case 2:return a;case 3:return 0}}"
        );

        let output = minify_no_mangle(
            "function f(x,__proto__){switch(x){case 1:return{__proto__};case 2:return{__proto__:__proto__}}}",
        );
        assert_eq!(
            output,
            "function f(x,__proto__){switch(x){case 1:return{__proto__};case 2:return{__proto__:__proto__}}}"
        );
    }

    #[test]
    fn tail_return_void() {
        let no_mangle = no_mangle();

        let output = minify_stable("function f(){return void side()}", &no_mangle);
        assert_eq!(output, "function f(){side()}");

        let output = minify_stable("async function* f(){return void side()}", &no_mangle);
        assert_eq!(output, "async function*f(){return void side()}");
    }

    #[test]
    fn return_void_tail_guards() {
        let no_mangle = no_mangle();

        let output = minify_stable("function f(a){if(a)return void g();h()}", &no_mangle);
        assert_eq!(output, "function f(a){a?g():h()}");

        let output = minify_stable("function f(a){if(a){x();return void g()}h()}", &no_mangle);
        assert_eq!(output, "function f(a){a?(x(),g()):h()}");

        let output = minify_stable("async function*f(a){if(a)return void g();h()}", &no_mangle);
        assert_eq!(output, "async function*f(a){if(a)return void g();h()}");
    }
}
