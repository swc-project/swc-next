//! Statement-list compression (`sequences`, `join_vars`, `blocks`,
//! `hoist_funs`).
//!
//! Joins adjacent expression statements with commas, merges adjacent
//! declarations of the same kind, moves property assignments into a preceding
//! object literal initializer, unwraps redundant blocks, and hoists function
//! declarations so neighboring statements can combine.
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

use rustc_hash::FxHashSet;
use swc_next_ecma_ast::{
    ArrowFunctionExpression, AssignmentOperator, AssignmentTargetData, Ast, BindingIdentifier,
    BindingPatternData, BlockStatement, Expr, ExprData, ForInStatement, ForStatement,
    ForStatementInit, ForStatementInitData, ForStatementLeftData, Function, GetSpan, IfStatement,
    NodeKind, NodeKindData, ObjectExpression, ObjectPropertyKind, ObjectPropertyKindData,
    PropertyKey, PropertyKeyData, PropertyKind, SetSpan, SimpleAssignmentTargetData, Span, Stmt,
    SubRange, VariableDeclaration, VariableDeclarator, VariableKind, Visit, VisitWith,
};

use super::{
    booleans::{Branches, negate, negation_cost_in},
    conditionals::{join_returns, merge_if_returns},
    dead_code::is_lexical,
    effects::may_have_side_effects,
    equiv, loops,
    side_effects::iife_forms,
    value::skip_parentheses,
    vars,
};
use crate::{CompressOptions, node_flags::NodeFlags};

/// Reusable buffers for rewriting one statement list at a time.
#[derive(Default)]
pub(super) struct StatementList {
    statements: Vec<Stmt>,
    /// Current input list being compressed.
    list: Option<SubRange<Stmt>>,
    /// Number of leading statements of the current `list` committed unchanged
    /// while `!self.changed`. Avoids writing to and clearing `self.statements`
    /// for unchanged lists and unchanged prefixes.
    prefix_len: usize,
    /// Most recently committed statement, for O(1) adjacency checks in
    /// `merge_if_returns` and `join_returns`.
    last_stmt: Option<Stmt>,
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
    /// The assignments of the open run that moved into an object literal.
    object_join: ObjectJoin,
    /// Whether the list is in an async generator; see `join_returns`.
    async_generator: bool,
    changed: bool,
    /// Whether `compress` exposed an assignment from a split branch or
    /// absorbed expressions into a lexical `for...in` head, which may create
    /// a new collapsing opportunity in a leading sequence.
    pub(super) exposed_sequence_candidate: bool,
    /// The number of `if` statements whose block statements `compress` moved
    /// after the `if`; see `swap_exit_if`. They can end a function body now,
    /// where its tail rewrite applies to them.
    pub(super) swapped_exit_ifs: u32,
    /// Whether function declarations of the list move before an open run;
    /// see `compress`.
    hoist_functions: bool,
    /// `(start, end)` when `statements[start..end]` follow the last moved
    /// function declaration and can all join a run, so the next function
    /// declaration moves before them without scanning them again.
    joined: Option<(usize, usize)>,
    /// Whether `var` declarations of the list may be hoisted (`join_vars` in a
    /// function scope).
    hoist_vars: bool,
    /// Whether initialized `var` runs may turn into assignments
    /// (`self.hoist_vars && options.hoist_vars`), which requires deferring
    /// expression-run flushes until the `var` run is decided.
    defer_var_hoist: bool,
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
        branches: &Branches<'_>,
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
        self.list = Some(list);
        self.prefix_len = 0;
        self.last_stmt = None;
        self.hoist_functions = hoist_functions;
        self.joined = None;
        self.hoist_vars = hoist_vars;
        self.defer_var_hoist = hoist_vars && options.hoist_vars;
        self.exposed_sequence_candidate = false;
        debug_assert!(self.statements.is_empty() && !self.changed);
        self.async_generator = async_generator;
        for id in list.iter() {
            let statement = ast.get_node_in_sub_range(id);
            self.push(ast, options, branches, statement);
        }
        self.object_join.finish(ast);
        if self.defer_var_hoist {
            self.resolve_declarations(ast, options);
        }
        self.flush_expressions(ast, options);
        self.flush_declarations(ast);
        let changed = std::mem::take(&mut self.changed);
        if !changed {
            debug_assert!(self.statements.is_empty());
            return None;
        }
        let list = replace_list(ast, list, &self.statements);
        self.statements.clear();
        Some(list)
    }

    #[inline]
    fn emit_unchanged(&mut self, ast: &Ast<'_>, statement: Stmt) {
        if self.changed {
            self.statements.push(statement);
        } else {
            debug_assert_eq!(
                self.list.unwrap().get_node(ast, self.prefix_len),
                Some(statement)
            );
            self.prefix_len += 1;
        }
        self.last_stmt = Some(statement);
    }

    #[inline]
    fn materialize(&mut self, ast: &Ast<'_>) {
        if !self.changed {
            self.materialize_slow(ast);
        }
    }

    #[inline(never)]
    fn materialize_slow(&mut self, ast: &Ast<'_>) {
        self.changed = true;
        if self.prefix_len > 0 {
            let list = self.list.unwrap();
            self.statements.reserve(list.len());
            for id in list.iter().take(self.prefix_len) {
                self.statements.push(ast.get_node_in_sub_range(id));
            }
        }
    }

    #[inline]
    fn pop_last(&mut self, ast: &Ast<'_>) {
        self.materialize(ast);
        self.statements.pop();
        self.last_stmt = self.statements.last().copied();
    }

    #[inline]
    fn output_len(&self) -> usize {
        if self.changed {
            self.statements.len()
        } else {
            self.prefix_len
        }
    }

    #[inline]
    fn output_at(&self, ast: &Ast<'_>, index: usize) -> Stmt {
        if self.changed {
            self.statements[index]
        } else {
            self.list.unwrap().get_node(ast, index).unwrap()
        }
    }

    #[inline]
    fn materialize_expressions(&mut self, ast: &Ast<'_>) {
        if self.expressions.is_empty()
            && let Some(first) = self.expression_run
            && let NodeKindData::ExpressionStatement(expression) = ast.kind_data(first.node_id())
        {
            push_expressions(ast, expression.expression(ast), &mut self.expressions);
        }
    }

    #[inline]
    fn materialize_declarators(&mut self, ast: &Ast<'_>, first: VariableDeclaration) {
        if self.declarators.is_empty() {
            self.declarators.extend(
                first
                    .declarators(ast)
                    .iter()
                    .map(|id| ast.get_node_in_sub_range(id)),
            );
        }
    }

    #[inline]
    fn push_declaration(
        &mut self,
        ast: &Ast<'_>,
        statement: Stmt,
        declaration: VariableDeclaration,
    ) {
        match self.declaration_run {
            None => {
                self.declaration_run = Some((statement, declaration));
                self.declaration_count = 1;
            }
            Some((_, first)) => {
                self.materialize_declarators(ast, first);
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
            }
        }
    }

    /// The last declarator of the open declaration run.
    fn last_declarator(&self, ast: &Ast<'_>) -> Option<VariableDeclarator> {
        let (_, first) = self.declaration_run?;
        match self.declarators.last() {
            Some(&last) => Some(last),
            None => first
                .declarators(ast)
                .iter()
                .next_back()
                .map(|id| ast.get_node_in_sub_range(id)),
        }
    }

    #[inline]
    fn push(
        &mut self,
        ast: &mut Ast<'_>,
        options: &CompressOptions,
        branches: &Branches<'_>,
        statement: Stmt,
    ) {
        let data = ast.kind_data(statement.node_id());
        if self.object_join.declarator.is_some()
            && !matches!(data, NodeKindData::ExpressionStatement(_))
        {
            self.object_join.finish(ast);
        }
        match data {
            NodeKindData::ExpressionStatement(expression) if options.sequences => {
                if self.defer_var_hoist {
                    self.resolve_declarations(ast, options);
                }
                let mut expression = expression.expression(ast);
                let mut rewritten = false;
                if options.join_vars
                    && options.pristine_globals
                    && self.expression_run.is_none()
                    && let Some(last) = self.last_declarator(ast)
                    && let Some(rest) = join_object_assignments(
                        ast,
                        branches,
                        &mut self.object_join,
                        last,
                        expression,
                    )
                {
                    self.materialize(ast);
                    let Some(rest) = rest else {
                        return;
                    };
                    expression = rest;
                    rewritten = true;
                }
                self.object_join.finish(ast);
                self.flush_declarations(ast);
                if self.expression_run.is_none() {
                    self.expression_run = Some(if rewritten {
                        let span = expression.span(ast);
                        ast.stmt_expression_statement(span, expression)
                    } else {
                        statement
                    });
                    self.expression_count = 1;
                } else {
                    self.materialize_expressions(ast);
                    self.expression_count += 1;
                    push_expressions(ast, expression, &mut self.expressions);
                }
            }
            NodeKindData::VariableDeclaration(declaration) if options.join_vars => {
                let kind = declaration.kind(ast);
                if self.hoist_vars
                    && kind == VariableKind::Var
                    && self.var_target != Some(declaration)
                    && self.hoist_uninitialized(ast, declaration)
                {
                    return;
                }
                let is_joinable = matches!(
                    kind,
                    VariableKind::Var | VariableKind::Let | VariableKind::Const
                ) && !declaration.declare(ast);
                if self.defer_var_hoist
                    && kind == VariableKind::Var
                    && is_joinable
                    && self
                        .declaration_run
                        .is_none_or(|(_, first)| first.kind(ast) == VariableKind::Var)
                {
                    // The open expression run waits for this run's decision.
                    self.push_declaration(ast, statement, declaration);
                    return;
                }
                if self.defer_var_hoist {
                    self.resolve_declarations(ast, options);
                }
                self.flush_expressions(ast, options);
                if !is_joinable {
                    self.flush_declarations(ast);
                    self.emit_unchanged(ast, statement);
                    return;
                }
                if let Some((_, first)) = self.declaration_run
                    && first.kind(ast) != kind
                {
                    self.flush_declarations(ast);
                }
                self.push_declaration(ast, statement, declaration);
            }
            NodeKindData::Function(_) if self.hoist_functions => {
                self.push_hoisted_function(ast, options, statement);
            }
            NodeKindData::EmptyStatement(_) if options.blocks => {
                self.materialize(ast);
            }
            // A merged block has not been compressed: the list that holds it
            // compresses its statements here, once. Blocks made by dead-code
            // removal can contain more blocks.
            NodeKindData::BlockStatement(block)
                if options.blocks && !declares_lexical(ast, block) =>
            {
                self.push_merged_block(ast, options, branches, block);
            }
            // `if (a) return; else b();` is `if (a) return; b();`.
            NodeKindData::IfStatement(branch)
                if options.conditionals
                    && branch.alternate(ast).is_some()
                    && let Some((first, rest)) = split_jump_else_if(ast, statement, branch) =>
            {
                self.push_split_if(ast, options, branches, first, rest);
            }
            _ => {
                if self.defer_var_hoist {
                    self.resolve_declarations(ast, options);
                }
                if self.hoist_vars
                    && self.declaration_run.is_none()
                    && let NodeKindData::ForStatement(for_statement) = data
                {
                    self.hoist_for_declaration(ast, options, for_statement);
                }
                if self.expression_run.is_some() {
                    self.absorb_expressions(ast, options, data);
                }
                if self.declaration_run.is_some() {
                    if let NodeKindData::ForStatement(for_statement) = data {
                        self.absorb_declarations(ast, for_statement);
                    } else {
                        self.flush_declarations(ast);
                    }
                }
                let mut statement = statement;
                if options.if_return {
                    match data {
                        // Adjacent `if (a) return X; if (b) return X;` with the
                        // same constant return value combine before joining a
                        // trailing return.
                        NodeKindData::IfStatement(branch)
                            if options.conditionals && branch.alternate(ast).is_none() =>
                        {
                            while let Some(previous) = self.last_stmt
                                && ast.node_kind(previous.node_id()) == NodeKind::IfStatement
                                && let Some(merged) =
                                    merge_if_returns(ast, branches, previous, statement)
                            {
                                self.pop_last(ast);
                                self.joined = None;
                                statement = merged;
                            }
                        }
                        // Each join makes a return that can join the `if` before it.
                        NodeKindData::ReturnStatement(_) | NodeKindData::ThrowStatement(_) => {
                            while let Some(previous) = self.last_stmt
                                && ast.node_kind(previous.node_id()) == NodeKind::IfStatement
                                && let Some(joined) = join_returns(
                                    ast,
                                    *branches,
                                    self.async_generator,
                                    previous,
                                    statement,
                                )
                            {
                                self.pop_last(ast);
                                self.joined = None;
                                statement = joined;
                            }
                            if options.conditionals
                                && options.blocks
                                && let Some(previous) = self.last_stmt
                                && let Some((swapped, body)) =
                                    swap_exit_if(ast, previous, statement)
                            {
                                self.pop_last(ast);
                                self.joined = None;
                                self.swapped_exit_ifs += 1;
                                // The swapped `if` can merge with an `if`
                                // before it that returns the same value.
                                self.push(ast, options, branches, swapped);
                                for id in body.iter() {
                                    let statement = ast.get_node_in_sub_range(id);
                                    self.push(ast, options, branches, statement);
                                }
                                return;
                            }
                        }
                        _ => {}
                    }
                }
                self.emit_unchanged(ast, statement);
            }
        }
    }

    #[inline(never)]
    fn push_hoisted_function(&mut self, ast: &Ast<'_>, options: &CompressOptions, statement: Stmt) {
        let len = self.output_len();
        let mut index = len;
        loop {
            if let Some((start, end)) = self.joined
                && index == end
            {
                index = start;
                break;
            }
            if index == 0 || !joins(ast, options, self.output_at(ast, index - 1)) {
                break;
            }
            index -= 1;
        }
        if index != len || self.expression_run.is_some() || self.declaration_run.is_some() {
            self.materialize(ast);
            self.statements.insert(index, statement);
            self.last_stmt = self.statements.last().copied();
            self.joined = Some((index + 1, self.statements.len()));
        } else {
            self.emit_unchanged(ast, statement);
            self.joined = Some((index + 1, len + 1));
        }
    }

    #[cold]
    #[inline(never)]
    fn push_merged_block(
        &mut self,
        ast: &mut Ast<'_>,
        options: &CompressOptions,
        branches: &Branches<'_>,
        block: BlockStatement,
    ) {
        self.materialize(ast);
        for id in block.body(ast).iter() {
            let statement = ast.get_node_in_sub_range(id);
            self.push(ast, options, branches, statement);
        }
    }

    #[cold]
    #[inline(never)]
    fn push_split_if(
        &mut self,
        ast: &mut Ast<'_>,
        options: &CompressOptions,
        branches: &Branches<'_>,
        first: Stmt,
        rest: Stmt,
    ) {
        self.materialize(ast);
        self.exposed_sequence_candidate = true;
        self.push(ast, options, branches, first);
        self.push(ast, options, branches, rest);
    }

    /// Removes a `var` statement without initializers, other than
    /// `var_target`, and adds its names to `hoisted_names`. It is removed
    /// whatever its neighbors are, so it does not separate the statements
    /// around it.
    fn hoist_uninitialized(&mut self, ast: &Ast<'_>, declaration: VariableDeclaration) -> bool {
        let removed = self.hoist_vars
            && vars::uninitialized(ast, declaration, self.var_target, &mut self.hoisted_names);
        if removed {
            self.materialize(ast);
        }
        removed
    }

    /// Decides the open `var` run of a list in a function. A run that
    /// becomes assignments joins the open expression run. Otherwise the
    /// expression run is closed before it, and the run stays open.
    #[cold]
    #[inline(never)]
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
        self.materialize_declarators(ast, declaration);
        if !vars::hoistable(ast, &self.declarators, options.hoist_vars) {
            self.flush_expressions(ast, options);
            return;
        }
        self.declaration_run = None;
        self.materialize(ast);
        let count = std::mem::take(&mut self.declaration_count);
        self.materialize_expressions(ast);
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
            let stmt = ast.stmt_expression_statement(span, expression);
            self.statements.push(stmt);
            self.last_stmt = Some(stmt);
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
    #[cold]
    #[inline(never)]
    fn hoist_for_declaration(
        &mut self,
        ast: &mut Ast<'_>,
        options: &CompressOptions,
        for_statement: ForStatement,
    ) {
        let Some(Some(declaration)) = for_init_declaration(ast, for_statement) else {
            return;
        };
        if self.var_target == Some(declaration) {
            return;
        }
        let decl_range = declaration.declarators(ast);
        if !options.hoist_vars
            && decl_range
                .iter()
                .any(|id| ast.get_node_in_sub_range(id).init(ast).is_some())
        {
            return;
        }
        let declarators: Vec<_> = decl_range
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .collect();
        if !vars::hoistable(ast, &declarators, options.hoist_vars) {
            return;
        }
        self.materialize(ast);
        let mut expressions = Vec::new();
        vars::assignments(ast, &declarators, &mut self.hoisted_names, &mut expressions);
        let init =
            (!expressions.is_empty()).then(|| ForStatementInit::Expr(sequence(ast, &expressions)));
        for_statement.set_init(ast, init);
    }

    /// Closes the open expression run as one expression statement.
    #[inline]
    fn flush_expressions(&mut self, ast: &mut Ast<'_>, options: &CompressOptions) {
        let Some(first) = self.expression_run.take() else {
            return;
        };
        let count = std::mem::take(&mut self.expression_count);
        if count == 1 {
            debug_assert!(self.expressions.is_empty());
            self.emit_unchanged(ast, first);
            return;
        }
        self.flush_expressions_multi(ast, options);
    }

    #[inline(never)]
    fn flush_expressions_multi(&mut self, ast: &mut Ast<'_>, options: &CompressOptions) {
        self.materialize(ast);
        iife_forms(ast, options, &mut self.expressions, true);
        let expression = self.take_sequence(ast);
        let span = expression.span(ast);
        let stmt = ast.stmt_expression_statement(span, expression);
        self.statements.push(stmt);
        self.last_stmt = Some(stmt);
    }

    /// Builds one expression from the open expression run.
    fn take_sequence(&mut self, ast: &mut Ast<'_>) -> Expr {
        let expression = sequence(ast, &self.expressions);
        self.expressions.clear();
        expression
    }

    /// Moves the open expression run into the leading expression of
    /// `statement`, which runs right after it.
    #[inline(never)]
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
                self.materialize_expressions(ast);
                if for_in_can_absorb(ast, statement, &self.expressions) {
                    if let ForStatementLeftData::VariableDeclaration(decl) =
                        ast.for_statement_left_data(statement.left(ast))
                        && matches!(decl.kind(ast), VariableKind::Let | VariableKind::Const)
                    {
                        self.exposed_sequence_candidate = true;
                    }
                    Some(statement.right(ast))
                } else {
                    if self.expression_count == 1 {
                        self.expressions.clear();
                    }
                    self.flush_expressions(ast, options);
                    return;
                }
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
        self.materialize_expressions(ast);
        self.expression_run = None;
        self.expression_count = 0;
        self.materialize(ast);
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
    #[inline]
    fn flush_declarations(&mut self, ast: &mut Ast<'_>) {
        let Some((statement, declaration)) = self.declaration_run.take() else {
            return;
        };
        let count = std::mem::take(&mut self.declaration_count);
        if count == 1 {
            self.declarators.clear();
            self.emit_unchanged(ast, statement);
            return;
        }
        self.flush_declarations_multi(ast, statement, declaration);
    }

    #[inline(never)]
    fn flush_declarations_multi(
        &mut self,
        ast: &mut Ast<'_>,
        statement: Stmt,
        declaration: VariableDeclaration,
    ) {
        self.materialize(ast);
        // The first declaration keeps its node, so hoisting records of
        // removed branches still find every name it now declares.
        set_declarators(ast, declaration, &self.declarators);
        self.declarators.clear();
        self.statements.push(statement);
        self.last_stmt = Some(statement);
    }

    /// Moves an open `var` run into the initializer of a following `for`.
    #[cold]
    #[inline(never)]
    fn absorb_declarations(&mut self, ast: &mut Ast<'_>, for_statement: ForStatement) {
        let Some((_, first)) = self.declaration_run else {
            return;
        };
        if first.kind(ast) != VariableKind::Var {
            // A lexical declaration would become scoped to the loop.
            self.flush_declarations(ast);
            return;
        }
        match for_init_declaration(ast, for_statement) {
            Some(Some(declaration)) => {
                if self.var_target == Some(first) {
                    self.var_target = Some(declaration);
                }
                self.materialize_declarators(ast, first);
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
        self.declarators.clear();
        self.materialize(ast);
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

/// Moves the leading assignments of `expression` to static properties of
/// the binding that `declarator` initializes with an object literal into
/// that literal: `var o = {}; o.a = 1, o.b = "c", g()` becomes
/// `var o = { a: 1, b: "c" }; g()`.
///
/// The literal takes the moved properties when `join` finishes; until then,
/// `join` holds them, and the next expression statement of the run can add
/// more. Returns `None` when no assignment moves, `Some(None)` when all of
/// `expression` moves, and otherwise the expressions that remain.
///
/// An assigned value has no side effects and does not read the binding
/// outside nested functions, so it cannot observe the object before the
/// assignment. A literal with an accessor or a `__proto__` entry is kept,
/// because an assignment can call a setter that defining the property does
/// not; the setters of `Object.prototype` are assumed to be standard
/// (`pristine_globals`).
fn join_object_assignments(
    ast: &mut Ast<'_>,
    branches: &Branches<'_>,
    join: &mut ObjectJoin,
    declarator: VariableDeclarator,
    expression: Expr,
) -> Option<Option<Expr>> {
    let BindingPatternData::BindingIdentifier(binding) =
        ast.binding_pattern_data(declarator.id(ast))
    else {
        return None;
    };
    let name = ast.get_utf8(binding.name(ast));
    if join.declarator != Some(declarator) {
        debug_assert!(join.declarator.is_none());
        let init = declarator.init(ast)?;
        let ExprData::ObjectExpression(object) = ast.expr_data(skip_parentheses(ast, init)) else {
            return None;
        };
        if !object.properties(ast).iter().all(|id| {
            match ast.object_property_kind_data(ast.get_node_in_sub_range(id)) {
                ObjectPropertyKindData::ObjectProperty(property) => {
                    property.kind(ast) == PropertyKind::Init
                        && (property.computed(ast) || !is_proto_key(ast, property.key(ast)))
                }
                ObjectPropertyKindData::SpreadElement(_) => true,
            }
        }) {
            return None;
        }
        for id in object.properties(ast).iter() {
            let property = ast.get_node_in_sub_range(id);
            if let ObjectPropertyKindData::ObjectProperty(data) =
                ast.object_property_kind_data(property)
                && !data.computed(ast)
                && let Some(key) = static_key(ast, data.key(ast))
            {
                join.keys.insert(key.to_owned());
            }
            join.properties.push(property);
        }
        join.declarator = Some(declarator);
        join.object = Some(object);
    }
    let mut expressions = Vec::new();
    push_expressions(ast, expression, &mut expressions);
    let mut moved = 0;
    for &item in &expressions {
        let Some((key, value)) = property_assignment(ast, branches.flags, name, item) else {
            break;
        };
        // A repeated key would print the earlier value too.
        let Some(static_key) = static_key(ast, key) else {
            break;
        };
        if !join.keys.insert(static_key.to_owned()) {
            break;
        }
        if let ExprData::AssignmentExpression(assignment) = ast.expr_data(item)
            && let AssignmentTargetData::SimpleAssignmentTarget(target) =
                ast.assignment_target_data(assignment.left(ast))
            && let SimpleAssignmentTargetData::MemberExpression(member) =
                ast.simple_assignment_target_data(target)
        {
            let mut removed = branches.removed_reads.borrow_mut();
            equiv::record_removed_expr_reads(ast, member.object(ast), branches.flags, &mut removed);
        }
        let span = item.span(ast);
        join.properties
            .push(ast.object_property_kind_object_property(
                span,
                key,
                value,
                PropertyKind::Init,
                false,
                false,
                false,
            ));
        moved += 1;
    }
    if moved == 0 {
        return None;
    }
    join.changed = true;
    let rest = &expressions[moved..];
    Some((!rest.is_empty()).then(|| sequence(ast, rest)))
}

/// The properties that `join_object_assignments` moves into the object
/// literal of a declarator. The literal takes them in `finish`, once, so that
/// a long run of assignments does not copy the properties for each one.
#[derive(Default)]
pub(super) struct ObjectJoin {
    /// The declarator whose literal takes the properties.
    declarator: Option<VariableDeclarator>,
    /// The literal that `declarator` initializes.
    object: Option<ObjectExpression>,
    /// The properties of the literal, followed by the moved ones.
    properties: Vec<ObjectPropertyKind>,
    /// The static keys of `properties`.
    keys: FxHashSet<OwnedKey>,
    /// Whether an assignment moved.
    changed: bool,
}

impl ObjectJoin {
    /// Gives the literal its properties when an assignment moved, and ends
    /// the join.
    fn finish(&mut self, ast: &mut Ast<'_>) {
        if let Some(object) = self.object.take()
            && std::mem::take(&mut self.changed)
        {
            let range = ast.add_sub_range(self.properties.iter().copied());
            object.set_properties(ast, range);
        }
        self.declarator = None;
        self.properties.clear();
        self.keys.clear();
    }
}

/// The key and value of `name.key = value` or `name["key"] = value` whose
/// `name` is a local reference, whose key is not `__proto__`, and whose value
/// can move into the object literal that initializes `name`; see
/// `join_object_assignments`.
fn property_assignment<'a>(
    ast: &mut Ast<'a>,
    flags: &NodeFlags,
    name: &str,
    item: Expr,
) -> Option<(PropertyKey, Expr)> {
    let ExprData::AssignmentExpression(assignment) = ast.expr_data(item) else {
        return None;
    };
    if assignment.operator(ast) != AssignmentOperator::Assign {
        return None;
    }
    let AssignmentTargetData::SimpleAssignmentTarget(target) =
        ast.assignment_target_data(assignment.left(ast))
    else {
        return None;
    };
    let SimpleAssignmentTargetData::MemberExpression(member) =
        ast.simple_assignment_target_data(target)
    else {
        return None;
    };
    if member.optional(ast) {
        return None;
    }
    let ExprData::IdentifierReference(object) = ast.expr_data(member.object(ast)) else {
        return None;
    };
    // A reference that dynamic lookup or the global object can resolve may
    // not read the value of the declarator.
    if ast.get_utf8(object.name(ast)) != name || !flags.is_local_ref(member.object(ast).node_id()) {
        return None;
    }
    let value = assignment.right(ast);
    // An anonymous function or class would take its name from the key.
    if may_have_side_effects(ast, value)
        || reads_name(ast, value, name)
        || crate::mangle::takes_name(ast, value, true, true)
    {
        return None;
    }
    let property = member.property(ast);
    let key = if member.computed(ast) {
        let PropertyKeyData::Expr(key) = ast.property_key_data(property) else {
            return None;
        };
        match ast.expr_data(skip_parentheses(ast, key)) {
            ExprData::StringLiteral(literal) => {
                if ast.get_wtf8(literal.value(ast)).as_bytes() == b"__proto__" {
                    return None;
                }
                property
            }
            ExprData::NumericLiteral(_) => property,
            _ => return None,
        }
    } else {
        if is_proto_key(ast, property) {
            return None;
        }
        property
    };
    Some((key, value))
}

/// The name of a static property key.
#[derive(PartialEq)]
enum StaticKey<'a> {
    Name(&'a [u8]),
    Number(u64),
}

impl StaticKey<'_> {
    fn to_owned(&self) -> OwnedKey {
        match *self {
            StaticKey::Name(name) => OwnedKey::Name(name.into()),
            StaticKey::Number(bits) => OwnedKey::Number(bits),
        }
    }
}

/// A `StaticKey` that does not borrow the AST.
#[derive(PartialEq, Eq, Hash)]
enum OwnedKey {
    Name(Box<[u8]>),
    Number(u64),
}

/// The name of a property key that is an identifier name or a string or
/// numeric literal.
fn static_key<'a>(ast: &Ast<'a>, key: PropertyKey) -> Option<StaticKey<'a>> {
    match ast.property_key_data(key) {
        PropertyKeyData::IdentifierName(name) => {
            Some(StaticKey::Name(ast.get_utf8(name.name(ast)).as_bytes()))
        }
        PropertyKeyData::Expr(expr) => match ast.expr_data(skip_parentheses(ast, expr)) {
            ExprData::StringLiteral(literal) => {
                Some(StaticKey::Name(ast.get_wtf8(literal.value(ast)).as_bytes()))
            }
            ExprData::NumericLiteral(literal) => {
                Some(StaticKey::Number(literal.value(ast).to_bits()))
            }
            _ => None,
        },
    }
}

/// Whether a non-computed property key is `__proto__`.
fn is_proto_key(ast: &Ast<'_>, key: PropertyKey) -> bool {
    match ast.property_key_data(key) {
        PropertyKeyData::IdentifierName(name) => ast.get_utf8(name.name(ast)) == "__proto__",
        PropertyKeyData::Expr(expr) => matches!(
            ast.expr_data(expr),
            ExprData::StringLiteral(literal)
                if ast.get_wtf8(literal.value(ast)).as_bytes() == b"__proto__"
        ),
    }
}

/// Whether `expr` reads `name` outside nested functions, or can run code
/// that reads it. A `/*#__PURE__*/` call has no side effects when dropped,
/// but its callee runs when the value moves, and can read `name` before
/// the literal is assigned to it.
fn reads_name(ast: &Ast<'_>, expr: Expr, name: &str) -> bool {
    let mut finder = NameReads {
        ast,
        name,
        found: false,
    };
    expr.visit_with(&mut finder);
    finder.found
}

struct NameReads<'a, 'b> {
    ast: &'b Ast<'a>,
    name: &'b str,
    found: bool,
}

impl<'a> Visit<'a> for NameReads<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn enter_node(&mut self, node: NodeKindData) {
        match node {
            NodeKindData::IdentifierReference(reference)
                if self.ast.get_utf8(reference.name(self.ast)) == self.name =>
            {
                self.found = true;
            }
            NodeKindData::CallExpression(_)
            | NodeKindData::NewExpression(_)
            | NodeKindData::TaggedTemplateExpression(_) => self.found = true,
            _ => {}
        }
    }

    fn visit_function(&mut self, _node: Function) {}

    fn visit_arrow_function_expression(&mut self, _node: ArrowFunctionExpression) {}
}

/// Rewrites `if (a) { b; return c; } return d;`, whose block always ends in
/// a `return` or `throw`, as `if (!a) return d; b; return c;` when negating
/// `a` does not make it longer, so that removing the braces and adding a `;`
/// shortens the list. Returns the new `if` and the statements of the block,
/// which follow it in the list. `exit` is the `return` or `throw` statement
/// that follows `previous`.
///
/// The block must not declare block-scoped names, which would move to the
/// enclosing list.
fn swap_exit_if(ast: &mut Ast<'_>, previous: Stmt, exit: Stmt) -> Option<(Stmt, SubRange<Stmt>)> {
    let (test, body) = exit_if_parts(ast, previous, exit)?;
    let test = negate(ast, test, true);
    let span = Span::new(previous.span(ast).start, exit.span(ast).end);
    Some((ast.stmt_if_statement(span, test, exit, None), body))
}

/// Whether the last two statements of `list` are an `if` and a `return` or
/// `throw` that `swap_exit_if` rewrites.
pub(super) fn ends_in_exit_if(ast: &Ast<'_>, list: SubRange<Stmt>) -> bool {
    let mut iter = list.iter();
    let (Some(exit), Some(previous)) = (iter.next_back(), iter.next_back()) else {
        return false;
    };
    exit_if_parts(
        ast,
        ast.get_node_in_sub_range(previous),
        ast.get_node_in_sub_range(exit),
    )
    .is_some()
}

/// The test and the block statements of the `if` statement `previous` for
/// `swap_exit_if`.
fn exit_if_parts(ast: &Ast<'_>, previous: Stmt, exit: Stmt) -> Option<(Expr, SubRange<Stmt>)> {
    if !matches!(
        ast.kind_data(exit.node_id()),
        NodeKindData::ReturnStatement(_) | NodeKindData::ThrowStatement(_)
    ) {
        return None;
    }
    let NodeKindData::IfStatement(branch) = ast.kind_data(previous.node_id()) else {
        return None;
    };
    if branch.alternate(ast).is_some() {
        return None;
    }
    let NodeKindData::BlockStatement(block) = ast.kind_data(branch.consequent(ast).node_id())
    else {
        return None;
    };
    let body = block.body(ast);
    let last = ast.get_node_in_sub_range(body.iter().next_back()?);
    if body.len() < 2
        || !matches!(
            ast.kind_data(last.node_id()),
            NodeKindData::ReturnStatement(_) | NodeKindData::ThrowStatement(_)
        )
        || declares_lexical(ast, block)
        || declares_var(ast, body)
    {
        return None;
    }
    let test = branch.test(ast);
    // The braces of the block are removed, and a `;` ends the moved exit.
    if negation_cost_in(ast, test, true, None, None) >= 1 {
        return None;
    }
    Some((test, body))
}

/// Whether `statements` include a `var` declaration. The reduce passes run
/// before statements are rebuilt and leave a `var` in a nested block alone, so
/// moving it out of the block would leave work for a second pass.
fn declares_var(ast: &Ast<'_>, statements: SubRange<Stmt>) -> bool {
    statements.iter().any(|id| {
        matches!(
            ast.kind_data(ast.get_node_in_sub_range(id).node_id()),
            NodeKindData::VariableDeclaration(declaration)
                if declaration.kind(ast) == VariableKind::Var
        )
    })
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
