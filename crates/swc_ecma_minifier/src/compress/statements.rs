//! Statement-list compression (`sequences`, `join_vars`, `blocks`,
//! `hoist_funs`).
//!
//! Joins adjacent expression statements with commas, merges adjacent
//! declarations of the same kind, unwraps redundant blocks, and hoists
//! function declarations so neighboring statements can combine.
//!
//! ```js
//! // Before
//! a();
//! b();
//! var x = 1;
//! var y = 2;
//! return x + y;
//!
//! // After
//! a(), b();
//! var x = 1, y = 2;
//! return x + y;
//! ```

use swc_next_ecma_ast::{
    Ast, BindingIdentifier, BlockStatement, Expr, ExprData, ForInStatement, ForStatement,
    ForStatementInit, ForStatementInitData, ForStatementLeftData, GetSpan, IfStatement,
    NodeKindData, SetSpan, Span, Stmt, SubRange, VariableDeclaration, VariableDeclarator,
    VariableKind,
};

use super::{
    booleans::{Branches, negate},
    conditionals::{join_returns, merge_if_returns},
    dead_code::is_lexical,
    loops,
    side_effects::iife_forms,
    vars,
};
use crate::CompressOptions;

/// Reusable buffers for rewriting one statement list at a time.
#[derive(Default)]
pub(super) struct StatementList {
    statements: Vec<Stmt>,
    /// Expressions of the open run of expression statements.
    expressions: Vec<Expr>,
    /// The first statement of the open run of expression statements.
    expression_run: Option<Stmt>,
    /// Number of statements in the open expression run.
    expression_count: usize,
    /// Declarators of the open run of declarations.
    declarators: Vec<VariableDeclarator>,
    /// The first declaration of the open run of declarations.
    declaration_run: Option<(Stmt, VariableDeclaration)>,
    /// Number of statements in the open declaration run.
    declaration_count: usize,
    /// Whether the list is in an async generator; see `join_returns`.
    async_generator: bool,
    changed: bool,
    /// Whether `compress` exposed an assignment from a split branch or
    /// absorbed expressions into a lexical `for...in` head, which may create
    /// a new collapsing opportunity in a leading sequence.
    pub(super) exposed_sequence_candidate: bool,
    /// Whether function declarations of the list move before an open run;
    /// see `compress`.
    hoist_functions: bool,
    /// `(start, end)` when `statements[start..end]` follow the last moved
    /// function declaration and can all join a run, so the next function
    /// declaration moves before them without scanning them again.
    joined: Option<(usize, usize)>,
    /// Whether `var` declarations of the list become assignments; see
    /// `compress`.
    hoist_vars: bool,
    /// The first `var` declaration of the enclosing function, which keeps
    /// its names and declares the names of the others. A run that joins it
    /// into a `for` initializer updates it.
    pub(super) var_target: Option<VariableDeclaration>,
    /// Names of `var` declarations that became assignments, to be declared
    /// in the function.
    pub(super) hoisted_names: Vec<BindingIdentifier>,
}

impl StatementList {
    /// Rewrites `list`, and returns the new list if anything changed.
    ///
    /// With `blocks`, empty statements are removed, and blocks that declare
    /// no block-scoped names are merged into the list. With `sequences`,
    /// adjacent expression statements are joined with the comma operator and
    /// moved into a following `if`, `return`, `throw`, `switch`, `for`, or
    /// `for...in` statement. With `join_vars`, adjacent declarations of the same kind
    /// are joined, and `var` declarations move into a following `for` loop.
    /// `branches` rewrite the conditional expressions that joins build.
    /// `async_generator` is whether the list is in an async generator.
    ///
    /// With `hoist_functions`, for the list of a function body, a program,
    /// or a class static block, a function declaration moves before the
    /// expression statements and declarations that precede it, up to the
    /// previous function declaration, so they can join the statements after
    /// it. Such a declaration is initialized when the scope is entered, so
    /// its statement does nothing, and declarations of the same name keep
    /// their order. A function declaration in a block is not moved: outside
    /// strict code, its statement copies the function to the enclosing
    /// function scope.
    ///
    /// With `hoist_vars`, for a list in a function, a run of `var`
    /// declarations or the `var` initializer of a `for` loop becomes
    /// assignments when that is shorter, or, without `options.hoist_vars`,
    /// is removed when it has no initializers, and its names are added to
    /// `hoisted_names`, which the caller declares in `var_target`. The run
    /// that holds `var_target` is kept. Expression statements before a run
    /// stay open until the run is decided, so they can join its assignments.
    #[expect(clippy::too_many_arguments)]
    pub(super) fn compress(
        &mut self,
        ast: &mut Ast<'_>,
        options: &CompressOptions,
        branches: Branches<'_>,
        async_generator: bool,
        list: SubRange<Stmt>,
        hoist_functions: bool,
        hoist_vars: bool,
    ) -> Option<SubRange<Stmt>> {
        if list.is_empty()
            || (!options.blocks
                && !options.sequences
                && !options.join_vars
                && !options.if_return
                && !options.conditionals)
        {
            return None;
        }
        let hoist_vars = hoist_vars && options.join_vars;
        if list.len() == 1 {
            let statement = ast.get_node_in_sub_range(list.first().unwrap());
            let may_change = match ast.kind_data(statement.node_id()) {
                NodeKindData::EmptyStatement(_) | NodeKindData::BlockStatement(_) => options.blocks,
                NodeKindData::IfStatement(branch) => {
                    options.conditionals && branch.alternate(ast).is_some()
                }
                NodeKindData::VariableDeclaration(vd) => {
                    hoist_vars && vd.kind(ast) == VariableKind::Var
                }
                NodeKindData::ForStatement(_) => hoist_vars,
                _ => false,
            };
            if !may_change {
                return None;
            }
        }
        self.hoist_functions = hoist_functions;
        self.joined = None;
        self.hoist_vars = hoist_vars;
        self.exposed_sequence_candidate = false;
        debug_assert!(self.statements.is_empty() && !self.changed);
        self.async_generator = async_generator;
        for id in list.iter() {
            let statement = ast.get_node_in_sub_range(id);
            self.push(ast, options, branches, statement);
        }
        self.resolve_declarations(ast, options);
        self.flush_expressions(ast, options);
        self.flush_declarations(ast);
        let changed = std::mem::take(&mut self.changed);
        let list = changed.then(|| replace_list(ast, list, &self.statements));
        self.statements.clear();
        list
    }

    fn push(
        &mut self,
        ast: &mut Ast<'_>,
        options: &CompressOptions,
        branches: Branches<'_>,
        statement: Stmt,
    ) {
        let data = ast.kind_data(statement.node_id());
        match data {
            NodeKindData::Function(_) if self.hoist_functions => {
                let mut index = self.statements.len();
                loop {
                    if let Some((start, end)) = self.joined
                        && index == end
                    {
                        index = start;
                        break;
                    }
                    if index == 0 || !joins(ast, options, self.statements[index - 1]) {
                        break;
                    }
                    index -= 1;
                }
                if index != self.statements.len()
                    || self.expression_run.is_some()
                    || self.declaration_run.is_some()
                {
                    self.changed = true;
                }
                self.statements.insert(index, statement);
                self.joined = Some((index + 1, self.statements.len()));
            }
            NodeKindData::EmptyStatement(_) if options.blocks => {
                self.changed = true;
            }
            // A merged block has not been compressed: the list that holds it
            // compresses its statements here, once. Blocks made by dead-code
            // removal can contain more blocks.
            NodeKindData::BlockStatement(block)
                if options.blocks && !declares_lexical(ast, block) =>
            {
                self.changed = true;
                for id in block.body(ast).iter() {
                    let statement = ast.get_node_in_sub_range(id);
                    self.push(ast, options, branches, statement);
                }
            }
            NodeKindData::ExpressionStatement(expression) if options.sequences => {
                self.resolve_declarations(ast, options);
                self.flush_declarations(ast);
                if self.expression_run.is_none() {
                    self.expression_run = Some(statement);
                    self.expression_count = 1;
                } else {
                    self.materialize_expression_run(ast);
                    self.expression_count += 1;
                    push_expressions(ast, expression.expression(ast), &mut self.expressions);
                }
            }
            NodeKindData::VariableDeclaration(declaration) if options.join_vars => {
                if self.hoist_uninitialized(ast, declaration) {
                    return;
                }
                let kind = declaration.kind(ast);
                let is_joinable = matches!(
                    kind,
                    VariableKind::Var | VariableKind::Let | VariableKind::Const
                ) && !declaration.declare(ast);
                if self.hoist_vars
                    && options.hoist_vars
                    && kind == VariableKind::Var
                    && is_joinable
                    && self
                        .declaration_run
                        .is_none_or(|(_, first)| first.kind(ast) == VariableKind::Var)
                {
                    // The open expression run waits for this run's decision.
                    self.push_declaration_run(ast, statement, declaration);
                    return;
                }
                self.resolve_declarations(ast, options);
                self.flush_expressions(ast, options);
                if !is_joinable {
                    self.flush_declarations(ast);
                    self.statements.push(statement);
                    return;
                }
                if let Some((_, first)) = self.declaration_run
                    && first.kind(ast) != kind
                {
                    self.flush_declarations(ast);
                }
                self.push_declaration_run(ast, statement, declaration);
            }
            // `if (a) return; else b();` is `if (a) return; b();`.
            NodeKindData::IfStatement(branch)
                if options.conditionals
                    && let Some((first, rest)) = split_jump_else_if(ast, statement, branch) =>
            {
                self.changed = true;
                self.exposed_sequence_candidate = true;
                self.push(ast, options, branches, first);
                self.push(ast, options, branches, rest);
            }
            _ => {
                self.resolve_declarations(ast, options);
                if self.declaration_run.is_none()
                    && let NodeKindData::ForStatement(for_statement) = data
                {
                    self.hoist_for_declaration(ast, options, for_statement);
                }
                if self.expression_run.is_some() {
                    self.absorb_expressions(ast, options, data);
                }
                if self.declaration_run.is_some() {
                    self.absorb_declarations(ast, data);
                }
                let mut statement = statement;
                if options.if_return {
                    match data {
                        // Adjacent `if (a) return X; if (b) return X;` with the
                        // same constant return value combine before joining a
                        // trailing return.
                        NodeKindData::IfStatement(_) if options.conditionals => {
                            while let Some(&previous) = self.statements.last()
                                && let Some(merged) = merge_if_returns(ast, previous, statement)
                            {
                                self.changed = true;
                                self.statements.pop();
                                self.joined = None;
                                statement = merged;
                            }
                        }
                        // Each join makes a return that can join the `if` before it.
                        NodeKindData::ReturnStatement(_) | NodeKindData::ThrowStatement(_) => {
                            while let Some(&previous) = self.statements.last()
                                && let Some(joined) = join_returns(
                                    ast,
                                    branches,
                                    self.async_generator,
                                    previous,
                                    statement,
                                )
                            {
                                self.changed = true;
                                self.statements.pop();
                                self.joined = None;
                                statement = joined;
                            }
                        }
                        _ => {}
                    }
                }
                self.statements.push(statement);
            }
        }
    }

    #[inline]
    fn materialize_expression_run(&mut self, ast: &Ast<'_>) {
        if self.expression_count == 1 && self.expressions.is_empty() {
            let first = self.expression_run.unwrap();
            if let NodeKindData::ExpressionStatement(expression) = ast.kind_data(first.node_id()) {
                push_expressions(ast, expression.expression(ast), &mut self.expressions);
            }
        }
    }

    #[inline]
    fn materialize_declaration_run(&mut self, ast: &Ast<'_>) {
        if self.declaration_count == 1 && self.declarators.is_empty() {
            let (_, first) = self.declaration_run.unwrap();
            self.declarators.extend(
                first
                    .declarators(ast)
                    .iter()
                    .map(|id| ast.get_node_in_sub_range(id)),
            );
        }
    }

    /// Adds a declaration to the open run, or opens a run with it. A joined
    /// run keeps the node of its first declaration, so that node becomes
    /// `var_target` when a later declaration of the run was the target.
    #[inline]
    fn push_declaration_run(
        &mut self,
        ast: &Ast<'_>,
        statement: Stmt,
        declaration: VariableDeclaration,
    ) {
        if let Some((_, first)) = self.declaration_run {
            self.materialize_declaration_run(ast);
            if self.var_target == Some(declaration) {
                self.var_target = Some(first);
            }
            self.declaration_count += 1;
            self.declarators.extend(
                declaration
                    .declarators(ast)
                    .iter()
                    .map(|id| ast.get_node_in_sub_range(id)),
            );
        } else {
            self.declaration_run = Some((statement, declaration));
            self.declaration_count = 1;
        }
    }

    /// Removes a `var` statement without initializers, other than
    /// `var_target`, and adds its names to `hoisted_names`. It is removed
    /// whatever its neighbors are, so it does not separate the statements
    /// around it.
    fn hoist_uninitialized(&mut self, ast: &Ast<'_>, declaration: VariableDeclaration) -> bool {
        let removed = self.hoist_vars
            && vars::uninitialized(ast, declaration, self.var_target, &mut self.hoisted_names);
        self.changed |= removed;
        removed
    }

    /// Decides the open `var` run of a list in a function. A run that
    /// becomes assignments joins the open expression run. Otherwise the
    /// expression run is closed before it, and the run stays open.
    fn resolve_declarations(&mut self, ast: &mut Ast<'_>, options: &CompressOptions) {
        if !self.hoist_vars || !options.hoist_vars {
            return;
        }
        let Some((first, declaration)) = self.declaration_run else {
            return;
        };
        if declaration.kind(ast) != VariableKind::Var {
            return;
        }
        if self.var_target == Some(declaration) {
            self.flush_expressions(ast, options);
            return;
        }
        self.materialize_declaration_run(ast);
        if !vars::hoistable(ast, &self.declarators, options.hoist_vars) {
            self.flush_expressions(ast, options);
            return;
        }
        self.declaration_run = None;
        self.changed = true;
        let count = std::mem::take(&mut self.declaration_count);
        self.materialize_expression_run(ast);
        let start = self.expressions.len();
        let declarators = std::mem::take(&mut self.declarators);
        vars::assignments(
            ast,
            &declarators,
            &mut self.hoisted_names,
            &mut self.expressions,
        );
        self.declarators = declarators;
        self.declarators.clear();
        if self.expressions.len() == start {
            return;
        }
        if !options.sequences {
            let expression = self.take_sequence(ast);
            let span = expression.span(ast);
            self.statements
                .push(ast.stmt_expression_statement(span, expression));
            return;
        }
        if self.expression_run.is_none() {
            self.expression_run = Some(first);
        }
        // The run no longer holds one unchanged expression statement.
        self.expression_count += count + 1;
    }

    /// Replaces the `var` initializer of a `for` loop with assignments when
    /// that is shorter, unless it is `var_target`.
    fn hoist_for_declaration(
        &mut self,
        ast: &mut Ast<'_>,
        options: &CompressOptions,
        for_statement: ForStatement,
    ) {
        if !self.hoist_vars {
            return;
        }
        let Some(Some(declaration)) = for_init_declaration(ast, for_statement) else {
            return;
        };
        if self.var_target == Some(declaration) {
            return;
        }
        let declarators: Vec<_> = declaration
            .declarators(ast)
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .collect();
        if !vars::hoistable(ast, &declarators, options.hoist_vars) {
            return;
        }
        self.changed = true;
        let mut expressions = Vec::new();
        vars::assignments(ast, &declarators, &mut self.hoisted_names, &mut expressions);
        let init =
            (!expressions.is_empty()).then(|| ForStatementInit::Expr(sequence(ast, &expressions)));
        for_statement.set_init(ast, init);
    }

    /// Closes the open expression run as one expression statement.
    fn flush_expressions(&mut self, ast: &mut Ast<'_>, options: &CompressOptions) {
        let Some(first) = self.expression_run.take() else {
            return;
        };
        let count = std::mem::take(&mut self.expression_count);
        if count == 1 {
            if !self.expressions.is_empty() {
                self.expressions.clear();
            }
            self.statements.push(first);
            return;
        }
        self.changed = true;
        iife_forms(ast, options, &mut self.expressions, true);
        let expression = self.take_sequence(ast);
        let span = expression.span(ast);
        self.statements
            .push(ast.stmt_expression_statement(span, expression));
    }

    /// Builds one expression from the open expression run.
    fn take_sequence(&mut self, ast: &mut Ast<'_>) -> Expr {
        let expression = sequence(ast, &self.expressions);
        self.expressions.clear();
        expression
    }

    /// Moves the open expression run into the leading expression of
    /// `statement`, which runs right after it.
    fn absorb_expressions(
        &mut self,
        ast: &mut Ast<'_>,
        options: &CompressOptions,
        data: NodeKindData,
    ) {
        // The expression the run joins, or `None` for an empty `for`
        // initializer.
        let target = match data {
            NodeKindData::IfStatement(statement) => Some(statement.test(ast)),
            NodeKindData::ReturnStatement(statement) if statement.argument(ast).is_some() => {
                statement.argument(ast)
            }
            NodeKindData::ThrowStatement(statement) => Some(statement.argument(ast)),
            NodeKindData::SwitchStatement(statement) => Some(statement.discriminant(ast)),
            // The object of a `for...in` loop is evaluated before its left
            // side binds or assigns anything.
            NodeKindData::ForInStatement(statement) => {
                self.materialize_expression_run(ast);
                if !for_in_can_absorb(ast, statement, &self.expressions) {
                    self.flush_expressions(ast, options);
                    return;
                }
                if let ForStatementLeftData::VariableDeclaration(decl) =
                    ast.for_statement_left_data(statement.left(ast))
                    && matches!(decl.kind(ast), VariableKind::Let | VariableKind::Const)
                {
                    self.exposed_sequence_candidate = true;
                }
                Some(statement.right(ast))
            }
            NodeKindData::ForStatement(statement) => match statement
                .init(ast)
                .map(|init| ast.for_statement_init_data(init))
            {
                None => None,
                Some(ForStatementInitData::Expr(init)) => Some(init),
                // Only the declaration's initializers are expressions.
                Some(ForStatementInitData::VariableDeclaration(_)) => {
                    self.flush_expressions(ast, options);
                    return;
                }
            },
            _ => {
                self.flush_expressions(ast, options);
                return;
            }
        };
        self.materialize_expression_run(ast);
        self.expression_run = None;
        self.expression_count = 0;
        self.changed = true;
        if let Some(target) = target {
            push_expressions(ast, target, &mut self.expressions);
        }
        iife_forms(ast, options, &mut self.expressions, false);
        let expression = self.take_sequence(ast);
        match data {
            NodeKindData::IfStatement(statement) => statement.set_test(ast, expression),
            NodeKindData::ReturnStatement(statement) => {
                statement.set_argument(ast, Some(expression))
            }
            NodeKindData::ThrowStatement(statement) => statement.set_argument(ast, expression),
            NodeKindData::SwitchStatement(statement) => statement.set_discriminant(ast, expression),
            NodeKindData::ForInStatement(statement) => statement.set_right(ast, expression),
            NodeKindData::ForStatement(statement) => {
                statement.set_init(ast, Some(ForStatementInit::Expr(expression)));
            }
            _ => unreachable!(),
        }
    }

    /// Closes the open declaration run as one declaration.
    fn flush_declarations(&mut self, ast: &mut Ast<'_>) {
        let Some((statement, declaration)) = self.declaration_run.take() else {
            return;
        };
        let count = std::mem::take(&mut self.declaration_count);
        if count > 1 {
            self.changed = true;
            // The first declaration keeps its node, so hoisting records of
            // removed branches still find every name it now declares.
            set_declarators(ast, declaration, &self.declarators);
            self.declarators.clear();
        } else if !self.declarators.is_empty() {
            self.declarators.clear();
        }
        self.statements.push(statement);
    }

    /// Moves an open `var` run into the initializer of a following `for`.
    fn absorb_declarations(&mut self, ast: &mut Ast<'_>, data: NodeKindData) {
        let Some((_, first)) = self.declaration_run else {
            return;
        };
        let NodeKindData::ForStatement(for_statement) = data else {
            self.flush_declarations(ast);
            return;
        };
        if first.kind(ast) != VariableKind::Var {
            // A lexical declaration would become scoped to the loop.
            self.flush_declarations(ast);
            return;
        }
        match for_init_declaration(ast, for_statement) {
            Some(Some(declaration)) => {
                self.materialize_declaration_run(ast);
                if self.var_target == Some(first) {
                    self.var_target = Some(declaration);
                }
                self.declarators.extend(
                    declaration
                        .declarators(ast)
                        .iter()
                        .map(|id| ast.get_node_in_sub_range(id)),
                );
                set_declarators(ast, declaration, &self.declarators);
            }
            Some(None) => {
                if self.declaration_count > 1 {
                    set_declarators(ast, first, &self.declarators);
                }
                for_statement.set_init(ast, Some(ForStatementInit::VariableDeclaration(first)));
            }
            None => {
                self.flush_declarations(ast);
                return;
            }
        }
        self.declaration_run = None;
        self.declaration_count = 0;
        if !self.declarators.is_empty() {
            self.declarators.clear();
        }
        self.changed = true;
    }
}

/// Whether `expressions` can move into the object of a `for...in` loop.
///
/// `let` and `const` names are in their temporal dead zone while the object
/// is evaluated, so the expressions must not mention them. A `var`
/// initializer, allowed in sloppy mode, runs before the object.
fn for_in_can_absorb(ast: &Ast<'_>, statement: ForInStatement, expressions: &[Expr]) -> bool {
    let ForStatementLeftData::VariableDeclaration(declaration) =
        ast.for_statement_left_data(statement.left(ast))
    else {
        return true;
    };
    let declarators = declaration.declarators(ast);
    match declaration.kind(ast) {
        VariableKind::Var => declarators
            .iter()
            .all(|id| ast.get_node_in_sub_range(id).init(ast).is_none()),
        VariableKind::Let | VariableKind::Const => {
            let names = loops::bound_names(ast, declaration);
            !loops::mentions(ast, expressions, &names)
        }
        _ => false,
    }
}

/// Returns `Some(None)` for a `for` loop without an initializer, and
/// `Some(Some(_))` for one that declares `var` names. Returns `None`
/// otherwise.
fn for_init_declaration(
    ast: &Ast<'_>,
    statement: ForStatement,
) -> Option<Option<VariableDeclaration>> {
    let Some(init) = statement.init(ast) else {
        return Some(None);
    };
    match ast.for_statement_init_data(init) {
        ForStatementInitData::VariableDeclaration(declaration)
            if declaration.kind(ast) == VariableKind::Var && !declaration.declare(ast) =>
        {
            Some(Some(declaration))
        }
        _ => None,
    }
}

/// Whether `statement` is an expression statement or a declaration that a
/// run of `sequences` or `join_vars` can join.
fn joins(ast: &Ast<'_>, options: &CompressOptions, statement: Stmt) -> bool {
    match ast.kind_data(statement.node_id()) {
        NodeKindData::ExpressionStatement(_) => options.sequences,
        NodeKindData::VariableDeclaration(declaration) => {
            options.join_vars && joinable(ast, declaration)
        }
        _ => false,
    }
}

fn joinable(ast: &Ast<'_>, declaration: VariableDeclaration) -> bool {
    matches!(
        declaration.kind(ast),
        VariableKind::Var | VariableKind::Let | VariableKind::Const
    ) && !declaration.declare(ast)
}

fn set_declarators(
    ast: &mut Ast<'_>,
    declaration: VariableDeclaration,
    declarators: &[VariableDeclarator],
) {
    let start = declaration.span(ast).start;
    let end = declarators.last().map_or(start, |last| last.span(ast).end);
    let declarators = ast.add_sub_range(declarators.iter().copied());
    declaration.set_declarators(ast, declarators);
    declaration.set_span(ast, Span::new(start, end.max(declaration.span(ast).end)));
}

/// Stores `statements` as the list that replaces `list`. A list that is not
/// longer than `list` takes its slots, so the AST does not grow.
pub(super) fn replace_list(
    ast: &mut Ast<'_>,
    list: SubRange<Stmt>,
    statements: &[Stmt],
) -> SubRange<Stmt> {
    if statements.len() > list.len() {
        return ast.add_sub_range(statements.iter().copied());
    }
    let mut kept = list;
    kept.split_off(statements.len());
    for (slot, statement) in kept.iter().zip(statements) {
        kept.replace_slot(ast, slot, *statement);
    }
    kept
}

/// Appends `expression` to `expressions`, splicing in the items of a
/// sequence.
pub(super) fn push_expressions(ast: &Ast<'_>, expression: Expr, expressions: &mut Vec<Expr>) {
    match ast.expr_data(expression) {
        ExprData::SequenceExpression(sequence) => expressions.extend(
            sequence
                .expressions(ast)
                .iter()
                .map(|id| ast.get_node_in_sub_range(id)),
        ),
        _ => expressions.push(expression),
    }
}

/// Joins `expressions` with the comma operator.
pub(super) fn sequence(ast: &mut Ast<'_>, expressions: &[Expr]) -> Expr {
    match expressions {
        [expression] => *expression,
        [first, .., last] => {
            let span = Span::new(first.span(ast).start, last.span(ast).end);
            let expressions = ast.add_sub_range(expressions.iter().copied());
            Expr::SequenceExpression(ast.sequence_expression(span, expressions))
        }
        [] => unreachable!(),
    }
}

/// Whether a block's statements declare block-scoped names.
pub(super) fn declares_lexical(ast: &Ast<'_>, block: BlockStatement) -> bool {
    block
        .body(ast)
        .iter()
        .any(|id| is_lexical(ast, ast.get_node_in_sub_range(id)))
}

/// Replaces a block body with its only statement, or with an empty statement
/// when it has none. Blocks that declare block-scoped names are kept.
pub(super) fn unwrap_block(ast: &mut Ast<'_>, body: Stmt) -> Stmt {
    let NodeKindData::BlockStatement(block) = ast.kind_data(body.node_id()) else {
        return body;
    };
    let statements = block.body(ast);
    match statements.len() {
        0 => ast.stmt_empty_statement(body.span(ast)),
        1 => {
            let statement = ast.get_node_in_sub_range(statements.first().unwrap());
            if is_lexical(ast, statement) {
                body
            } else {
                statement
            }
        }
        _ => body,
    }
}

/// Unwraps the bodies of an `if` statement.
///
/// When an `else` follows, a consequent that ends in an `if` without `else`
/// is kept in, or wrapped in, a block, so the `else` does not move to the
/// inner `if`. Bodies inside the consequent may have been unwrapped already.
pub(super) fn unwrap_if(ast: &mut Ast<'_>, statement: IfStatement) {
    let consequent = statement.consequent(ast);
    let unwrapped = unwrap_block(ast, consequent);
    let Some(alternate) = statement.alternate(ast) else {
        statement.set_consequent(ast, unwrapped);
        return;
    };
    let unwrapped_alternate = unwrap_block(ast, alternate);
    statement.set_alternate(ast, Some(unwrapped_alternate));
    if !ends_in_open_if(ast, unwrapped) {
        statement.set_consequent(ast, unwrapped);
    } else if unwrapped == consequent {
        let span = consequent.span(ast);
        let body = ast.add_sub_range([consequent]);
        let block = ast.stmt_block_statement(span, body);
        statement.set_consequent(ast, block);
    }
}

/// Whether `statement` ends in an `if` without `else`, which would take an
/// `else` that follows `statement`.
pub(super) fn ends_in_open_if(ast: &Ast<'_>, statement: Stmt) -> bool {
    match ast.kind_data(statement.node_id()) {
        NodeKindData::IfStatement(statement) => statement
            .alternate(ast)
            .is_none_or(|alternate| ends_in_open_if(ast, alternate)),
        NodeKindData::LabeledStatement(statement) => ends_in_open_if(ast, statement.body(ast)),
        NodeKindData::WhileStatement(statement) => ends_in_open_if(ast, statement.body(ast)),
        NodeKindData::ForStatement(statement) => ends_in_open_if(ast, statement.body(ast)),
        NodeKindData::ForInStatement(statement) => ends_in_open_if(ast, statement.body(ast)),
        NodeKindData::ForOfStatement(statement) => ends_in_open_if(ast, statement.body(ast)),
        NodeKindData::WithStatement(statement) => ends_in_open_if(ast, statement.body(ast)),
        _ => false,
    }
}

/// Splits `if (a) b; else c;`, where a branch always jumps, into an `if`
/// statement without `else` and the other branch: `if (a) return; else
/// c();` into `if (a) return;` and `c();`, and `if (a) b(); else return;`
/// into `if (!a) return;` and `b();`.
///
/// A branch that declares a name stays in the `if` statement: a lexical
/// declaration would change its scope, and a `var` declaration directly in
/// a function body can be inlined, which only a repeated pass would do.
pub(super) fn split_jump_else_if(
    ast: &mut Ast<'_>,
    statement: Stmt,
    branch: IfStatement,
) -> Option<(Stmt, Stmt)> {
    let alternate = branch.alternate(ast)?;
    let consequent = branch.consequent(ast);
    let span = statement.span(ast);
    let test = branch.test(ast);
    if always_jumps(ast, consequent) && !declares(ast, alternate) {
        return Some((
            ast.stmt_if_statement(span, test, consequent, None),
            alternate,
        ));
    }
    if always_jumps(ast, alternate) && !declares(ast, consequent) {
        let test = negate(ast, test, true);
        return Some((
            ast.stmt_if_statement(span, test, alternate, None),
            consequent,
        ));
    }
    None
}

/// Whether `statement` declares a name in the list that holds it, or would
/// once its blocks are merged into that list.
fn declares(ast: &Ast<'_>, statement: Stmt) -> bool {
    match ast.kind_data(statement.node_id()) {
        NodeKindData::VariableDeclaration(_)
        | NodeKindData::Function(_)
        | NodeKindData::Class(_)
        | NodeKindData::TsFunction(_)
        | NodeKindData::TsTypeAliasDeclaration(_)
        | NodeKindData::TsInterfaceDeclaration(_)
        | NodeKindData::TsEnumDeclaration(_)
        | NodeKindData::TsModuleDeclaration(_)
        | NodeKindData::TsGlobalDeclaration(_)
        | NodeKindData::TsImportEqualsDeclaration(_) => true,
        NodeKindData::BlockStatement(block) => block
            .body(ast)
            .iter()
            .any(|id| declares(ast, ast.get_node_in_sub_range(id))),
        _ => is_lexical(ast, statement),
    }
}

/// Whether `statement` never completes normally: it ends in a `return`,
/// `throw`, `break`, or `continue` statement on every path.
pub(super) fn always_jumps(ast: &Ast<'_>, statement: Stmt) -> bool {
    match ast.kind_data(statement.node_id()) {
        NodeKindData::ReturnStatement(_)
        | NodeKindData::ThrowStatement(_)
        | NodeKindData::BreakStatement(_)
        | NodeKindData::ContinueStatement(_) => true,
        NodeKindData::BlockStatement(block) => block
            .body(ast)
            .iter()
            .next_back()
            .is_some_and(|id| always_jumps(ast, ast.get_node_in_sub_range(id))),
        NodeKindData::IfStatement(statement) => {
            always_jumps(ast, statement.consequent(ast))
                && statement
                    .alternate(ast)
                    .is_some_and(|alternate| always_jumps(ast, alternate))
        }
        _ => false,
    }
}
