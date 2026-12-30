//! Merges `var` declarations into the first `var` in a function (`join_vars`,
//! `hoist_vars`).
//!
//! `join_vars` hoists uninitialized `var` declarations and `var`s from removed
//! code; opt-in `hoist_vars` also turns initialized `var`s into assignments.
//!
//! ```js
//! // Before (hoist_vars: true)
//! var a = 1;
//! b();
//! var c = 2;
//!
//! // After
//! var a = 1, c;
//! b(), c = 2;
//! ```

use swc_next_ecma_ast::{
    AssignmentOperator, Ast, BindingIdentifier, BindingPatternData, Expr, ForStatement,
    ForStatementInitData, ForStatementLeft, ForStatementLeftData, FunctionBody, GetSpan, NodeId,
    NodeKindData, Stmt, VariableDeclaration, VariableDeclarator, VariableKind,
};

use super::dead_code;
use crate::id_map::IdMap;

/// The `var` names of an open function that move to one declaration.
///
/// The actual `names` and `loop_heads` buffers live as flat stacks on
/// `Compressor`, sliced from `names_start` and `loop_heads_start`, so entering
/// and exiting a function performs no heap allocation or drop.
#[derive(Clone, Copy)]
pub(super) struct Scope {
    /// Start index in `Compressor::var_names` for this function.
    pub(super) names_start: usize,
    /// Start index in `Compressor::var_loop_heads` for this function.
    pub(super) loop_heads_start: usize,
    /// The first `var` declaration of the function in source order, which
    /// keeps its names and declares `names`. `None` when it was removed.
    pub(super) target: Option<VariableDeclaration>,
    /// Whether the first declaration was found, so a later one does not
    /// replace a removed one.
    pub(super) found: bool,
    /// The outermost open statement or `catch` clause of the function that
    /// declares block-scoped names, tracked until the first `var` target is
    /// found. A declaration inside one is not a target.
    pub(super) lexical: Option<NodeId>,
}

impl Scope {
    #[inline]
    pub(super) fn new(names_start: usize, loop_heads_start: usize) -> Self {
        Self {
            names_start,
            loop_heads_start,
            target: None,
            found: false,
            lexical: None,
        }
    }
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
        let has_init = declarator.init(ast).is_some();
        if has_init && !assignments {
            return false;
        }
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
        if has_init {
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
    let declarators = declaration.declarators(ast);
    for id in declarators.iter() {
        let declarator = ast.get_node_in_sub_range(id);
        if declarator.init(ast).is_some() {
            return false;
        }
        let BindingPatternData::BindingIdentifier(binding) =
            ast.binding_pattern_data(declarator.id(ast))
        else {
            return false;
        };
        if matches!(
            ast.get_utf8(binding.name(ast)).as_bytes(),
            b"arguments" | b"eval"
        ) {
            return false;
        }
    }
    for id in declarators.iter() {
        let declarator = ast.get_node_in_sub_range(id);
        if let BindingPatternData::BindingIdentifier(binding) =
            ast.binding_pattern_data(declarator.id(ast))
        {
            names.push(binding);
        }
    }
    true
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
    let declaration = match ast.kind_data(statement.node_id()) {
        NodeKindData::VariableDeclaration(declaration) => declaration,
        NodeKindData::ForStatement(statement) => for_declaration(ast, statement)?,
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
pub(super) fn declare(
    ast: &mut Ast<'_>,
    body: FunctionBody,
    scope: &mut Scope,
    all_names: &mut Vec<BindingIdentifier>,
    all_loop_heads: &mut Vec<Stmt>,
) {
    let names_start = scope.names_start;
    let loop_heads_start = scope.loop_heads_start;
    if all_names.len() == names_start {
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
    if target.is_none()
        && (all_names.len() - names_start) == (all_loop_heads.len() - loop_heads_start)
    {
        all_names.truncate(names_start);
        all_loop_heads.truncate(loop_heads_start);
        return;
    }
    for statement in all_loop_heads.drain(loop_heads_start..) {
        replace_loop_head(ast, statement);
    }
    // A binding can be both moved and in removed code. Distinct declarations
    // of a name are kept: analyses count them.
    let mut seen = IdMap::default();
    let mut write = names_start;
    for read in names_start..all_names.len() {
        let binding = all_names[read];
        if seen.insert(binding.node_id(), ()).is_none() {
            all_names[write] = binding;
            write += 1;
        }
    }
    all_names.truncate(write);
    let declarators = dead_code::declarators(ast, &all_names[names_start..]);
    all_names.truncate(names_start);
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
    let left = match ast.kind_data(statement.node_id()) {
        NodeKindData::ForInStatement(statement) => statement.left(ast),
        NodeKindData::ForOfStatement(statement) => statement.left(ast),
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
    match ast.kind_data(statement.node_id()) {
        NodeKindData::ForInStatement(statement) => statement.set_left(ast, target),
        NodeKindData::ForOfStatement(statement) => statement.set_left(ast, target),
        _ => unreachable!(),
    }
}

#[inline]
pub(super) fn is_function(ast: &Ast<'_>, statement: Stmt) -> bool {
    matches!(
        ast.kind_data(statement.node_id()),
        NodeKindData::Function(_)
    )
}
