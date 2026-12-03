//! Jumps to the end of a function body or a loop body.
//!
//! A `return;` that ends a function body and a `continue;` that ends a loop
//! body do nothing. The statements after `if (a) return;` run only when `a`
//! is falsy, so they can move into an `else` branch, which `compress_if` can
//! then turn into an expression. A statement that ends the body is in tail
//! position too, so the branches of an `if` and the statements of a block
//! there are rewritten the same way.
//!
//! These rewrites run on the final statements of a body, before its list is
//! compressed, and compress each statement they build once.

use swc_next_ecma_ast::{Ast, Expr, GetSpan, LogicalOperator, Span, Stmt, StmtData, SubRange};

use super::{Compressor, booleans::negate, conditionals::chain, dead_code::is_lexical, statements};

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
    fn is(self, ast: &Ast<'_>, statement: Stmt) -> bool {
        match (self, ast.stmt_data(statement)) {
            (Self::Return, StmtData::ReturnStatement(statement)) => {
                statement.argument(ast).is_none()
            }
            (Self::Continue, StmtData::ContinueStatement(statement)) => {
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
        let mut statements = std::mem::take(&mut self.function_tail);
        statements.clear();
        let mut changed = self.flatten_held_blocks(ast, list, &mut statements);
        changed |= self.compress_tail_statements(ast, &mut statements, jump);
        let body = changed.then(|| ast.add_sub_range(statements.iter().copied()));
        self.function_tail = statements;
        body
    }

    /// Rewrites the body of a loop that `exit_stmt` leaves; see
    /// `compress_tail`.
    pub(super) fn compress_loop_tail(&mut self, ast: &mut Ast<'_>, node: Stmt) {
        let body = match ast.stmt_data(node) {
            StmtData::WhileStatement(statement) => statement.body(ast),
            StmtData::DoWhileStatement(statement) => statement.body(ast),
            StmtData::ForStatement(statement) => statement.body(ast),
            StmtData::ForInStatement(statement) => statement.body(ast),
            StmtData::ForOfStatement(statement) => statement.body(ast),
            _ => return,
        };
        let replacement = if let StmtData::BlockStatement(block) = ast.stmt_data(body) {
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
        match ast.stmt_data(node) {
            StmtData::WhileStatement(statement) => statement.set_body(ast, replacement),
            StmtData::DoWhileStatement(statement) => statement.set_body(ast, replacement),
            StmtData::ForStatement(statement) => statement.set_body(ast, replacement),
            StmtData::ForInStatement(statement) => statement.set_body(ast, replacement),
            StmtData::ForOfStatement(statement) => statement.set_body(ast, replacement),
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
    ) -> bool {
        let mut changed = false;
        if let Some(&last) = statements.last() {
            if jump.is(ast, last) {
                statements.pop();
                changed = true;
            } else if let Some(replacement) = self.tail_of(ast, last, jump) {
                *statements.last_mut().unwrap() = replacement;
                changed = true;
            }
        }
        let mut index = statements.len();
        while index > 0 {
            index -= 1;
            let Some((test, mut body)) = jump_guard(ast, statements[index], jump) else {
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
                let mut tests = vec![test];
                while index > 0
                    && let Some((test, body)) = jump_guard(ast, statements[index - 1], jump)
                    && body.is_empty()
                {
                    tests.push(test);
                    index -= 1;
                }
                let span = Span::new(statements[index].span(ast).start, end);
                let test = tests
                    .into_iter()
                    .rev()
                    .reduce(|left, right| chain(ast, span, left, right, LogicalOperator::Or))
                    .unwrap_or(test);
                match tail {
                    None => {
                        let body = ast.stmt_empty_statement(span);
                        ast.stmt_if_statement(span, test, body, None)
                    }
                    Some(tail) => {
                        let body = self.new_block(ast, span, &tail);
                        let test = negate(ast, test, true);
                        ast.stmt_if_statement(span, test, body, None)
                    }
                }
            } else {
                let span = Span::new(statements[index].span(ast).start, end);
                // The statements before the jump end the body too.
                self.compress_tail_statements(ast, &mut body, jump);
                let consequent = self.new_block(ast, span, &body);
                let alternate = tail.map(|tail| self.new_block(ast, span, &tail));
                let statement = ast.if_statement(span, test, consequent, alternate);
                statements::unwrap_if(ast, statement);
                Stmt::IfStatement(statement)
            };
            let replacement = self.compress_built_if(ast, replacement);
            statements.truncate(index);
            statements.push(replacement);
            changed = true;
        }
        changed
    }

    /// Rewrites a statement that ends a body that `jump` ends. Returns
    /// `None` when nothing changes.
    fn tail_of(&mut self, ast: &mut Ast<'_>, statement: Stmt, jump: Jump) -> Option<Stmt> {
        let span = statement.span(ast);
        match ast.stmt_data(statement) {
            _ if jump.is(ast, statement) => Some(ast.stmt_empty_statement(span)),
            StmtData::BlockStatement(block) => {
                let mut statements = Vec::new();
                self.flatten_held_blocks(ast, block.body(ast), &mut statements);
                if !self.compress_tail_statements(ast, &mut statements, jump) {
                    return None;
                }
                Some(self.new_block(ast, span, &statements))
            }
            StmtData::IfStatement(branch) => {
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

    /// Builds a compressed block of `statements`, or its only statement.
    fn new_block(&mut self, ast: &mut Ast<'_>, span: Span, statements: &[Stmt]) -> Stmt {
        let body = ast.add_sub_range(statements.iter().copied());
        let block = ast.block_statement(span, body);
        self.compress_held_list(ast, block);
        statements::unwrap_block(ast, Stmt::BlockStatement(block))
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
    /// `statements::split_jump_else`. Returns whether a statement was split.
    fn flatten_held_blocks(
        &self,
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
        &self,
        ast: &mut Ast<'_>,
        statement: Stmt,
        statements: &mut Vec<Stmt>,
    ) -> bool {
        match ast.stmt_data(statement) {
            StmtData::BlockStatement(block)
                if self.options.blocks && !statements::declares_lexical(ast, block) =>
            {
                self.flatten_held_blocks(ast, block.body(ast), statements)
            }
            StmtData::IfStatement(_)
                if self.options.conditionals
                    && let Some((first, rest)) = statements::split_jump_else(ast, statement) =>
            {
                statements.push(first);
                self.flatten_statement(ast, rest, statements);
                true
            }
            _ => {
                statements.push(statement);
                false
            }
        }
    }
}

/// The test of `if (test) jump;`, or of `if (test) { a(); jump; }` with the
/// statements before the jump.
fn jump_guard(ast: &Ast<'_>, statement: Stmt, jump: Jump) -> Option<(Expr, Vec<Stmt>)> {
    let StmtData::IfStatement(branch) = ast.stmt_data(statement) else {
        return None;
    };
    if branch.alternate(ast).is_some() {
        return None;
    }
    let consequent = branch.consequent(ast);
    if jump.is(ast, consequent) {
        return Some((branch.test(ast), Vec::new()));
    }
    let StmtData::BlockStatement(block) = ast.stmt_data(consequent) else {
        return None;
    };
    let mut body: Vec<_> = block
        .body(ast)
        .iter()
        .map(|id| ast.get_node_in_sub_range(id))
        .collect();
    if !jump.is(ast, body.pop()?) {
        return None;
    }
    Some((branch.test(ast), body))
}
