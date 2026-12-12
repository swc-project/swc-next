//! Shortens `while`, `do-while`, and `for` loops (`loops`).
//!
//! Removes constant-true loop tests, folds leading or trailing `if (a) break;`
//! into the loop condition, and unwraps `do ... while (false)`. Keeps
//! `while (a)` rather than `for (; a;)` for better gzip compression.
//!
//! ```js
//! // Before
//! while (true) { if (done) break; step(); }
//! do { work(); } while (false);
//!
//! // After
//! for (; !done; ) step();
//! work();
//! ```

use swc_next_ecma_ast::{
    Ast, BindingIdentifier, BlockStatement, BreakStatement, CallExpression, Class,
    ContinueStatement, DeclData, DoWhileStatement, Expr, ForInStatement, ForOfStatement,
    ForStatement, Function, GetSpan, IdentifierReference, LogicalOperator, Stmt, StmtData,
    SwitchStatement, VariableDeclaration, VariableKind, Visit, VisitWith, WhileStatement,
};

use super::{
    Compressor, booleans::negate, conditionals::chain, dead_code::is_lexical, statements,
    value::Value,
};

impl Compressor {
    /// Rewrites a loop after its body is compressed.
    ///
    /// A constant true test is removed, and `while (true)` and `do a; while
    /// (true)` become `for (;;)`. A leading `if (a) break;` moves into the
    /// loop test, a `for (;;)` loop that ends in `if (a) break;` becomes a
    /// `do` loop, and `do a; while (false)` becomes `a`.
    pub(super) fn compress_loop(&mut self, ast: &mut Ast<'_>, node: Stmt) -> Option<Stmt> {
        match ast.stmt_data(node) {
            StmtData::WhileStatement(statement) => {
                let body = statement.body(ast);
                let test = statement.test(ast);
                if is_true(ast, test) {
                    let span = node.span(ast);
                    let replacement = ast.for_statement(span, None, None, None, body);
                    return Some(self.compress_for(ast, replacement));
                }
                if let Some((Some(test), body)) = self.move_leading_breaks(ast, Some(test), body) {
                    // `test` is `a && b`, which is not a constant.
                    statement.set_test(ast, test);
                    statement.set_body(ast, body);
                }
                None
            }
            StmtData::ForStatement(statement) => {
                let replacement = self.compress_for(ast, statement);
                (replacement != node).then_some(replacement)
            }
            StmtData::DoWhileStatement(statement) => self.compress_do_while(ast, statement),
            _ => None,
        }
    }

    /// Removes a constant true test, moves leading `if (a) break;`
    /// statements into the test, and turns a `for (;;)` loop that ends in
    /// `if (a) break;` into a `do` loop.
    fn compress_for(&mut self, ast: &mut Ast<'_>, statement: ForStatement) -> Stmt {
        if statement.test(ast).is_some_and(|test| is_true(ast, test)) {
            statement.set_test(ast, None);
        }
        if let Some((test, body)) =
            self.move_leading_breaks(ast, statement.test(ast), statement.body(ast))
        {
            statement.set_test(ast, test.filter(|test| !is_true(ast, *test)));
            statement.set_body(ast, body);
        }
        let node = Stmt::ForStatement(statement);
        trailing_break_to_do(ast, statement).unwrap_or(node)
    }

    /// Moves the tests of `if (a) break;` statements that start the body of
    /// a `for` loop into the loop test, as `for (; t && !a;)`.
    ///
    /// The loop test runs right before the body, in the same iteration
    /// environment, so only the names that the body block declares could
    /// resolve differently. A test that mentions one of them or calls
    /// `eval` directly stays in the body.
    fn move_leading_breaks(
        &mut self,
        ast: &mut Ast<'_>,
        test: Option<Expr>,
        body: Stmt,
    ) -> Option<(Option<Expr>, Stmt)> {
        let block = match ast.stmt_data(body) {
            StmtData::BlockStatement(block) => Some(block),
            StmtData::IfStatement(_) => None,
            _ => return None,
        };
        let first = match block {
            Some(block) => ast.get_node_in_sub_range(block.body(ast).first()?),
            None => body,
        };
        leading_break(ast, first)?;
        let names = match block {
            Some(block) if statements::declares_lexical(ast, block) => lexical_names(ast, block)?,
            _ => Vec::new(),
        };
        let mut statements: Vec<Stmt> = match block {
            Some(block) => block
                .body(ast)
                .iter()
                .map(|id| ast.get_node_in_sub_range(id))
                .collect(),
            None => vec![body],
        };
        let mut tests = Vec::new();
        // Whether a branch moved into the list, where it can join its new
        // neighbors.
        let mut inserted = false;
        while let Some(&first) = statements.first()
            && let Some(exit) = leading_break(ast, first)
            && !mentions(ast, &[exit.test], &names)
        {
            tests.push((exit.test, exit.when));
            statements.remove(0);
            let Some(rest) = exit.rest else {
                continue;
            };
            inserted = true;
            match ast.stmt_data(rest) {
                // A function declaration in a branch is scoped like one in a
                // block.
                _ if is_lexical(ast, rest) => {
                    let span = rest.span(ast);
                    let list = ast.add_sub_range([rest]);
                    statements.insert(0, ast.stmt_block_statement(span, list));
                }
                StmtData::BlockStatement(inner)
                    if self.options.blocks && !statements::declares_lexical(ast, inner) =>
                {
                    let inner: Vec<_> = inner
                        .body(ast)
                        .iter()
                        .map(|id| ast.get_node_in_sub_range(id))
                        .collect();
                    statements.splice(0..0, inner);
                }
                _ => statements.insert(0, rest),
            }
        }
        if tests.is_empty() {
            return None;
        }
        let span = body.span(ast);
        let mut test = test;
        for (exit, when) in tests {
            let kept = if when { negate(ast, exit, true) } else { exit };
            test = Some(match test {
                Some(test) => chain(ast, span, test, kept, LogicalOperator::And),
                None => kept,
            });
        }
        let mut list = ast.add_sub_range(statements.iter().copied());
        if inserted && let Some(compressed) = self.compress_list(ast, list) {
            list = compressed;
        }
        let block = match block {
            Some(block) => block,
            None => ast.block_statement(span, list),
        };
        block.set_body(ast, list);
        let body = Stmt::BlockStatement(block);
        let body = if self.options.blocks {
            statements::unwrap_block(ast, body)
        } else {
            body
        };
        Some((test, body))
    }

    /// Replaces a `do` loop whose test is constant: `do a; while (true)`
    /// becomes `for (;;) a`, and `do a; while (false)` becomes `a` when no
    /// `break` or `continue` in `a` can target the loop.
    fn compress_do_while(
        &mut self,
        ast: &mut Ast<'_>,
        statement: DoWhileStatement,
    ) -> Option<Stmt> {
        let test = Value::of(ast, statement.test(ast))?.to_boolean()?;
        let body = statement.body(ast);
        if !test {
            return (!jumps_out(ast, body, true)).then_some(body);
        }
        let span = statement.span(ast);
        let body = if self.options.blocks {
            statements::unwrap_block(ast, body)
        } else {
            body
        };
        let replacement = ast.for_statement(span, None, None, None, body);
        Some(self.compress_for(ast, replacement))
    }
}

/// Whether a loop test is a constant that is always true.
fn is_true(ast: &Ast<'_>, test: Expr) -> bool {
    Value::of(ast, test).and_then(|value| value.to_boolean()) == Some(true)
}

/// A statement that ends the loop when its test is true or false.
struct Exit {
    test: Expr,
    /// Whether the loop ends when `test` is true.
    when: bool,
    /// The statement that runs when the loop continues.
    rest: Option<Stmt>,
}

/// Splits `if (a) break;`, `if (a) break; else b`, or `if (a) b; else
/// break;` into the test that ends the loop and the statement that runs
/// otherwise.
fn leading_break(ast: &Ast<'_>, statement: Stmt) -> Option<Exit> {
    let StmtData::IfStatement(branch) = ast.stmt_data(statement) else {
        return None;
    };
    let test = branch.test(ast);
    let consequent = branch.consequent(ast);
    let alternate = branch.alternate(ast);
    if is_break(ast, consequent) {
        return Some(Exit {
            test,
            when: true,
            rest: alternate,
        });
    }
    alternate
        .is_some_and(|alternate| is_break(ast, alternate))
        .then_some(Exit {
            test,
            when: false,
            rest: Some(consequent),
        })
}

/// Turns `for (;;) { a; if (b) break; }` into `do { a } while (!b)`.
///
/// A `continue` in `a` would skip the test of the `for` loop but not of
/// the `do` loop, so the body must not contain one that targets the loop.
fn trailing_break_to_do(ast: &mut Ast<'_>, statement: ForStatement) -> Option<Stmt> {
    if statement.init(ast).is_some()
        || statement.test(ast).is_some()
        || statement.update(ast).is_some()
    {
        return None;
    }
    let StmtData::BlockStatement(block) = ast.stmt_data(statement.body(ast)) else {
        return None;
    };
    let list = block.body(ast);
    let count = list.len();
    if count < 2 {
        return None;
    }
    let last = list.get_node(ast, count - 1)?;
    let StmtData::IfStatement(branch) = ast.stmt_data(last) else {
        return None;
    };
    if branch.alternate(ast).is_some() || !is_break(ast, branch.consequent(ast)) {
        return None;
    }
    let test = branch.test(ast);
    if statements::declares_lexical(ast, block)
        && lexical_names(ast, block).is_none_or(|names| mentions(ast, &[test], &names))
    {
        return None;
    }
    if list
        .iter()
        .take(count - 1)
        .any(|id| jumps_out(ast, ast.get_node_in_sub_range(id), false))
    {
        return None;
    }
    let test = negate(ast, test, true);
    let statements: Vec<Stmt> = list
        .iter()
        .take(count - 1)
        .map(|id| ast.get_node_in_sub_range(id))
        .collect();
    let list = ast.add_sub_range(statements);
    block.set_body(ast, list);
    let span = statement.span(ast);
    Some(ast.stmt_do_while_statement(span, Stmt::BlockStatement(block), test))
}

/// Whether `statement` is an unlabeled `break`.
fn is_break(ast: &Ast<'_>, statement: Stmt) -> bool {
    matches!(ast.stmt_data(statement), StmtData::BreakStatement(statement)
        if statement.label(ast).is_none())
}

/// The names that the lexical declarations of `block` bind, or `None` if a
/// declaration's names are not known.
fn lexical_names<'a>(ast: &Ast<'a>, block: BlockStatement) -> Option<Vec<&'a str>> {
    let mut names = Vec::new();
    for id in block.body(ast).iter() {
        let statement = ast.get_node_in_sub_range(id);
        if !is_lexical(ast, statement) {
            continue;
        }
        let StmtData::Declaration(declaration) = ast.stmt_data(statement) else {
            return None;
        };
        match ast.decl_data(declaration) {
            DeclData::VariableDeclaration(declaration) => {
                if !matches!(
                    declaration.kind(ast),
                    VariableKind::Let | VariableKind::Const
                ) {
                    return None;
                }
                names.extend(bound_names(ast, declaration));
            }
            DeclData::Function(function) => names.push(ast.get_utf8(function.id(ast)?.name(ast))),
            DeclData::Class(class) => names.push(ast.get_utf8(class.id(ast)?.name(ast))),
            _ => return None,
        }
    }
    Some(names)
}

/// The names that a variable declaration binds.
pub(super) fn bound_names<'a>(ast: &Ast<'a>, declaration: VariableDeclaration) -> Vec<&'a str> {
    let mut names = Vec::new();
    let mut collector = BindingNames {
        ast,
        names: &mut names,
    };
    for id in declaration.declarators(ast).iter() {
        ast.get_node_in_sub_range(id)
            .id(ast)
            .visit_with(&mut collector);
    }
    names
}

/// Collects the names that a binding pattern binds. Default values and
/// computed keys are skipped.
struct BindingNames<'a, 'b> {
    ast: &'b Ast<'a>,
    names: &'b mut Vec<&'a str>,
}

impl<'a> Visit<'a> for BindingNames<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn visit_expr(&mut self, _node: Expr) {}

    fn visit_binding_identifier(&mut self, node: BindingIdentifier) {
        self.names.push(self.ast.get_utf8(node.name(self.ast)));
    }
}

/// Whether `expressions` reference one of `names` or call `eval` directly, which can
/// reference any name. Nested functions are searched too, because they
/// resolve names where they are written.
pub(super) fn mentions(ast: &Ast<'_>, expressions: &[Expr], names: &[&str]) -> bool {
    if names.is_empty() {
        return false;
    }
    let mut finder = Mentions {
        ast,
        names,
        found: false,
    };
    for &expression in expressions {
        expression.visit_with(&mut finder);
        if finder.found {
            return true;
        }
    }
    false
}

struct Mentions<'a, 'b> {
    ast: &'b Ast<'a>,
    names: &'b [&'b str],
    found: bool,
}

impl<'a> Visit<'a> for Mentions<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn visit_call_expression(&mut self, node: CallExpression) {
        self.found |= crate::dynamic::direct_eval(self.ast, node).is_some();
        node.visit_children_with(self);
    }

    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        let name = self.ast.get_utf8(node.name(self.ast));
        if self.names.contains(&name) {
            self.found = true;
        }
    }
}

/// Whether a `continue` in `statement` targets the loop that holds it, or,
/// with `breaks`, a `break` does. A labeled jump is assumed to target the
/// loop: a labeled `do` loop whose body breaks to its label stays a loop.
fn jumps_out(ast: &Ast<'_>, statement: Stmt, breaks: bool) -> bool {
    let mut finder = Jumps {
        ast,
        breaks,
        loops: 0,
        switches: 0,
        found: false,
    };
    statement.visit_with(&mut finder);
    finder.found
}

/// Finds jumps out of a statement. Expressions are skipped: only the
/// functions and classes in them contain statements, and jumps cannot leave
/// those.
struct Jumps<'a, 'b> {
    ast: &'b Ast<'a>,
    breaks: bool,
    loops: u32,
    switches: u32,
    found: bool,
}

impl Jumps<'_, '_> {
    fn nested_loop(&mut self, visit: impl FnOnce(&mut Self)) {
        self.loops += 1;
        visit(self);
        self.loops -= 1;
    }
}

impl<'a> Visit<'a> for Jumps<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn visit_expr(&mut self, _node: Expr) {}

    fn visit_function(&mut self, _node: Function) {}

    fn visit_class(&mut self, _node: Class) {}

    fn visit_break_statement(&mut self, node: BreakStatement) {
        if self.breaks && (node.label(self.ast).is_some() || self.loops == 0 && self.switches == 0)
        {
            self.found = true;
        }
    }

    fn visit_continue_statement(&mut self, node: ContinueStatement) {
        if node.label(self.ast).is_some() || self.loops == 0 {
            self.found = true;
        }
    }

    fn visit_switch_statement(&mut self, node: SwitchStatement) {
        self.switches += 1;
        node.visit_children_with(self);
        self.switches -= 1;
    }

    fn visit_while_statement(&mut self, node: WhileStatement) {
        self.nested_loop(|this| node.visit_children_with(this));
    }

    fn visit_do_while_statement(&mut self, node: DoWhileStatement) {
        self.nested_loop(|this| node.visit_children_with(this));
    }

    fn visit_for_statement(&mut self, node: ForStatement) {
        self.nested_loop(|this| node.visit_children_with(this));
    }

    fn visit_for_in_statement(&mut self, node: ForInStatement) {
        self.nested_loop(|this| node.visit_children_with(this));
    }

    fn visit_for_of_statement(&mut self, node: ForOfStatement) {
        self.nested_loop(|this| node.visit_children_with(this));
    }
}
