//! Moving the names of `var` declarations to one declaration per function.
//!
//! A `var` binding belongs to its function wherever it is declared, so a
//! declaration in the middle of a function can become an assignment, and its
//! names can join the first `var` declaration of the function:
//! `var a = 1; b(); var c = 2` becomes `var a = 1, c; b(), c = 2`. A
//! declaration inside a block, a `switch`, a loop head, or a `catch` clause
//! that declares block-scoped names is not used, because a moved name can
//! conflict with them. With
//! `join_vars`, only declarations without initializers move; `hoist_vars`
//! also replaces initialized ones. Each decision depends only on the
//! declaration itself, so a repeated pass sees the same declarations and
//! makes the same decisions. The names that removed code declares are
//! declared in the same place, so removed code does not leave `var`
//! statements that a repeated pass would move.

use rustc_hash::FxHashSet;
use swc_next_ecma_ast::{
    AssignmentOperator, Ast, BindingIdentifier, BindingPatternData, DeclData, Expr, ForStatement,
    ForStatementInitData, ForStatementLeft, ForStatementLeftData, FunctionBody, GetSpan, NodeId,
    Stmt, StmtData, VariableDeclaration, VariableDeclarator, VariableKind,
};

use super::{dead_code, statements};

/// The `var` names of an open function that move to one declaration.
#[derive(Default)]
pub(super) struct Scope {
    /// Names to declare when the function body exits.
    pub(super) names: Vec<BindingIdentifier>,
    /// The first `var` declaration of the function in source order, which
    /// keeps its names and declares `names`. `None` when it was removed.
    pub(super) target: Option<VariableDeclaration>,
    /// Whether the first declaration was found, so a later one does not
    /// replace a removed one.
    pub(super) found: bool,
    /// `for (var a in b)` and `for (var a of b)` loops whose names are in
    /// `names`. Their declarations are replaced with the names only when the
    /// function keeps or gets a `var` declaration for other reasons.
    pub(super) loop_heads: Vec<Stmt>,
    /// The open statements and `catch` clauses of the function that declare
    /// block-scoped names. A declaration inside one is not a target.
    pub(super) lexical: Vec<NodeId>,
}

/// Whether a statement declares block-scoped names for the statements it
/// holds: a block or a `switch` with a block-scoped declaration, or a loop
/// whose head declares `let`, `const`, or `using` names.
pub(super) fn declares_lexical(ast: &Ast<'_>, statement: Stmt) -> bool {
    let left = match ast.stmt_data(statement) {
        StmtData::BlockStatement(block) => return statements::declares_lexical(ast, block),
        StmtData::SwitchStatement(statement) => {
            return statement.cases(ast).iter().any(|id| {
                let case = ast.get_node_in_sub_range(id);
                case.consequent(ast)
                    .iter()
                    .any(|id| dead_code::is_lexical(ast, ast.get_node_in_sub_range(id)))
            });
        }
        StmtData::ForStatement(statement) => {
            return for_declaration(ast, statement)
                .is_some_and(|declaration| declaration.kind(ast) != VariableKind::Var);
        }
        StmtData::ForInStatement(statement) => statement.left(ast),
        StmtData::ForOfStatement(statement) => statement.left(ast),
        _ => return false,
    };
    matches!(ast.for_statement_left_data(left), ForStatementLeftData::VariableDeclaration(declaration)
        if declaration.kind(ast) != VariableKind::Var)
}

/// Whether replacing `declarators` with assignments and declaring their
/// names elsewhere makes the output shorter. `var ` is removed, and each
/// initialized name is printed again with a comma in the other declaration.
/// The names of uninitialized declarators move with their commas.
/// Initialized declarators are only replaced with `assignments`.
pub(super) fn hoistable(
    ast: &Ast<'_>,
    declarators: &[VariableDeclarator],
    assignments: bool,
) -> bool {
    let mut cost = 0;
    for declarator in declarators {
        let BindingPatternData::BindingIdentifier(binding) =
            ast.binding_pattern_data(declarator.id(ast))
        else {
            return false;
        };
        let name = ast.get_utf8(binding.name(ast)).as_bytes();
        // Strict code rejects these assignment targets.
        if matches!(name, b"arguments" | b"eval") {
            return false;
        }
        if declarator.init(ast).is_some() {
            if !assignments {
                return false;
            }
            cost += 1 + name.len();
        }
    }
    cost < "var ".len()
}

/// Appends an assignment for each initialized declarator to `expressions`,
/// and the bound names to `names`. The declarators must be `hoistable`.
pub(super) fn assignments(
    ast: &mut Ast<'_>,
    declarators: &[VariableDeclarator],
    names: &mut Vec<BindingIdentifier>,
    expressions: &mut Vec<Expr>,
) {
    for declarator in declarators {
        let BindingPatternData::BindingIdentifier(binding) =
            ast.binding_pattern_data(declarator.id(ast))
        else {
            unreachable!();
        };
        names.push(binding);
        if let Some(init) = declarator.init(ast) {
            let span = declarator.span(ast);
            let name = binding.name(ast);
            let target = ast.assignment_target_simple_assignment_target_identifier_reference(
                binding.span(ast),
                name,
            );
            expressions.push(ast.expr_assignment_expression(
                span,
                target,
                init,
                AssignmentOperator::Assign,
            ));
        }
    }
}

/// Appends the names of a `var` declaration without initializers, other
/// than `target`, to `names`, and returns whether its statement can be
/// removed.
pub(super) fn uninitialized(
    ast: &Ast<'_>,
    declaration: VariableDeclaration,
    target: Option<VariableDeclaration>,
    names: &mut Vec<BindingIdentifier>,
) -> bool {
    if declaration.kind(ast) != VariableKind::Var
        || declaration.declare(ast)
        || target == Some(declaration)
    {
        return false;
    }
    let declarators: Vec<_> = declaration
        .declarators(ast)
        .iter()
        .map(|id| ast.get_node_in_sub_range(id))
        .collect();
    if !hoistable(ast, &declarators, false) {
        return false;
    }
    self::names(ast, &declarators, names);
    true
}

/// Appends the names that `declarators` bind to `names`. The declarators
/// must be `hoistable`.
fn names(ast: &Ast<'_>, declarators: &[VariableDeclarator], names: &mut Vec<BindingIdentifier>) {
    names.extend(declarators.iter().filter_map(|declarator| {
        match ast.binding_pattern_data(declarator.id(ast)) {
            BindingPatternData::BindingIdentifier(binding) => Some(binding),
            _ => None,
        }
    }));
}

/// The `var` declaration of a `for (var a in b)` or `for (var a of b)` head
/// that declares one short name without an initializer. `var ` is removed,
/// and the name is printed again with a comma elsewhere.
pub(super) fn loop_head(ast: &Ast<'_>, left: ForStatementLeft) -> Option<BindingIdentifier> {
    let ForStatementLeftData::VariableDeclaration(declaration) = ast.for_statement_left_data(left)
    else {
        return None;
    };
    if declaration.kind(ast) != VariableKind::Var || declaration.declare(ast) {
        return None;
    }
    let declarators = declaration.declarators(ast);
    let declarator = ast.get_node_in_sub_range(declarators.first()?);
    if declarators.len() != 1 || declarator.init(ast).is_some() {
        return None;
    }
    let BindingPatternData::BindingIdentifier(binding) =
        ast.binding_pattern_data(declarator.id(ast))
    else {
        return None;
    };
    // Longer names are not shorter, and include `let` and `async`, which
    // cannot start a `for` head without a declaration.
    (1 + ast.get_utf8(binding.name(ast)).len() < "var ".len()).then_some(binding)
}

/// The `var` declaration that a statement directly holds, which can declare
/// more names: a `var` statement or the initializer of a `for` loop.
pub(super) fn holder(ast: &Ast<'_>, statement: Stmt) -> Option<VariableDeclaration> {
    let declaration = match ast.stmt_data(statement) {
        StmtData::Declaration(declaration) => match ast.decl_data(declaration) {
            DeclData::VariableDeclaration(declaration) => declaration,
            _ => return None,
        },
        StmtData::ForStatement(statement) => for_declaration(ast, statement)?,
        _ => return None,
    };
    (declaration.kind(ast) == VariableKind::Var && !declaration.declare(ast)).then_some(declaration)
}

fn for_declaration(ast: &Ast<'_>, statement: ForStatement) -> Option<VariableDeclaration> {
    match ast.for_statement_init_data(statement.init(ast)?) {
        ForStatementInitData::VariableDeclaration(declaration) => Some(declaration),
        ForStatementInitData::Expr(_) => None,
    }
}

/// Declares the names of `scope` in its target, or, when the traversal
/// removed the target, in the first `var` declaration of the function body
/// or in a new `var` statement after its leading function declarations.
/// Each moved declaration stays a declaration, so a name that more than one
/// declaration binds is declared more than once.
///
/// The `var` of a loop head is removed only when the names join a `var`
/// declaration that the function has or needs for other names: a new
/// `var` statement for loop heads alone is longer.
pub(super) fn declare(ast: &mut Ast<'_>, body: FunctionBody, scope: &mut Scope) {
    let names = &mut scope.names;
    if names.is_empty() {
        return;
    }
    let list = body.body(ast);
    let statements: Vec<Stmt> = list
        .iter()
        .map(|id| ast.get_node_in_sub_range(id))
        .collect();
    let target = scope.target.or_else(|| {
        statements
            .iter()
            .find_map(|statement| holder(ast, *statement))
    });
    // Each loop head adds one name.
    if target.is_none() && names.len() == scope.loop_heads.len() {
        names.clear();
        scope.loop_heads.clear();
        return;
    }
    for statement in scope.loop_heads.drain(..) {
        replace_loop_head(ast, statement);
    }
    // A binding can be both moved and in removed code. Distinct declarations
    // of a name are kept: analyses count them.
    let mut seen = FxHashSet::default();
    names.retain(|binding| seen.insert(binding.node_id()));
    let declarators = dead_code::declarators(ast, names);
    names.clear();
    match target {
        Some(target) => {
            let declarators: Vec<_> = target
                .declarators(ast)
                .iter()
                .map(|id| ast.get_node_in_sub_range(id))
                .chain(declarators)
                .collect();
            let declarators = ast.add_sub_range(declarators);
            target.set_declarators(ast, declarators);
        }
        None => {
            let index = statements
                .iter()
                .position(|statement| !is_function(ast, *statement))
                .unwrap_or(statements.len());
            let span = body.span(ast);
            let statement = dead_code::var_statement(ast, span, declarators);
            let mut statements = statements;
            statements.insert(index, statement);
            let list = ast.add_sub_range(statements);
            body.set_body(ast, list);
        }
    }
}

/// Replaces the `var` declaration of a loop head that `loop_head` accepts
/// with its name.
fn replace_loop_head(ast: &mut Ast<'_>, statement: Stmt) {
    let left = match ast.stmt_data(statement) {
        StmtData::ForInStatement(statement) => statement.left(ast),
        StmtData::ForOfStatement(statement) => statement.left(ast),
        _ => unreachable!(),
    };
    let Some(binding) = loop_head(ast, left) else {
        return;
    };
    let target = ast
        .for_statement_left_assignment_target_simple_assignment_target_identifier_reference(
            binding.span(ast),
            binding.name(ast),
        );
    match ast.stmt_data(statement) {
        StmtData::ForInStatement(statement) => statement.set_left(ast, target),
        StmtData::ForOfStatement(statement) => statement.set_left(ast, target),
        _ => unreachable!(),
    }
}

pub(super) fn is_function(ast: &Ast<'_>, statement: Stmt) -> bool {
    matches!(ast.stmt_data(statement), StmtData::Declaration(declaration)
        if matches!(ast.decl_data(declaration), DeclData::Function(_)))
}
