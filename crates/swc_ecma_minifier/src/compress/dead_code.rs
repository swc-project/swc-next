//! Removes unreachable branches and statements after jumps (`dead_code`).
//!
//! Preserves hoisted `var` declarations from eliminated code so function-scoped
//! bindings remain observable.
//!
//! ```js
//! // Before
//! if (false) { var x = 1; unused(); }
//! if (check() && false) unused();
//! return 1;
//! unreachable();
//!
//! // After
//! var x;
//! check();
//! return 1;
//! ```

use rustc_hash::FxHashSet;
use swc_next_ecma_ast::{
    Ast, BindingIdentifier, BindingPattern, BindingPatternData, Expr, ExprData, GetSpan,
    NodeKindData, Span, Stmt, VariableDeclaration, VariableDeclarator, VariableKind,
};

use super::value::skip_parentheses;

/// A hoisted declaration in an open function, in source order.
#[derive(Clone, Copy)]
pub(super) enum Hoisted {
    Var(VariableDeclaration),
    /// A function declaration. In a block, its hoisting depends on strict
    /// mode and on conflicting lexical names, so branches that contain one
    /// are kept.
    Function,
}

/// Returns the bindings that the `var` declarations in `entries` introduce,
/// excluding `exclude` and names that `keep` rejects, without duplicates.
///
/// Returns `None` if an entry is a function declaration or a binding cannot be
/// named.
pub(super) fn hoisted_bindings(
    ast: &Ast<'_>,
    entries: &[Hoisted],
    exclude: Option<VariableDeclaration>,
    keep: impl Fn(BindingIdentifier) -> bool,
) -> Option<Vec<BindingIdentifier>> {
    let mut bindings = Vec::new();
    for entry in entries {
        let Hoisted::Var(declaration) = *entry else {
            return None;
        };
        if exclude.is_some_and(|exclude| exclude.node_id() == declaration.node_id()) {
            continue;
        }
        for id in declaration.declarators(ast).iter() {
            let declarator = ast.get_node_in_sub_range(id);
            collect_bindings(ast, declarator.id(ast), &mut bindings)?;
        }
    }
    let mut names = FxHashSet::default();
    bindings.retain(|binding| keep(*binding) && names.insert(ast.get_utf8(binding.name(ast))));
    Some(bindings)
}

/// Appends the identifiers that `pattern` binds to `bindings`. Returns
/// `None` for a pattern that assigns to an existing target.
pub(super) fn collect_bindings(
    ast: &Ast<'_>,
    pattern: BindingPattern,
    bindings: &mut Vec<BindingIdentifier>,
) -> Option<()> {
    match ast.binding_pattern_data(pattern) {
        BindingPatternData::BindingIdentifier(binding) => bindings.push(binding),
        BindingPatternData::SimpleAssignmentTarget(_) => return None,
        BindingPatternData::AssignmentPattern(pattern) => {
            collect_bindings(ast, pattern.left(ast), bindings)?;
        }
        BindingPatternData::BindingRestElement(rest) => {
            collect_bindings(ast, rest.argument(ast), bindings)?;
        }
        BindingPatternData::ArrayPattern(pattern) => {
            for id in pattern.elements(ast).iter() {
                if let Some(element) = ast.get_node_in_sub_range(id) {
                    collect_bindings(ast, element, bindings)?;
                }
            }
            if let Some(rest) = pattern.rest(ast) {
                collect_bindings(ast, rest.argument(ast), bindings)?;
            }
        }
        BindingPatternData::ObjectPattern(pattern) => {
            for id in pattern.properties(ast).iter() {
                let property = ast.get_node_in_sub_range(id);
                collect_bindings(ast, property.value(ast), bindings)?;
            }
            if let Some(rest) = pattern.rest(ast) {
                collect_bindings(ast, rest.argument(ast), bindings)?;
            }
        }
    }
    Some(())
}

/// Builds uninitialized declarators that reuse the names of `bindings`.
pub(super) fn declarators(
    ast: &mut Ast<'_>,
    bindings: &[BindingIdentifier],
) -> Vec<VariableDeclarator> {
    bindings
        .iter()
        .map(|binding| {
            let span = binding.span(ast);
            let name = binding.name(ast);
            let id = ast.binding_pattern_binding_identifier(span, name);
            ast.variable_declarator(span, id, None, None, false)
        })
        .collect()
}

pub(super) fn var_statement(
    ast: &mut Ast<'_>,
    span: Span,
    declarators: Vec<VariableDeclarator>,
) -> Stmt {
    let declarators = ast.add_sub_range(declarators);
    ast.stmt_decl_variable_declaration(span, VariableKind::Var, declarators, false)
}

/// Whether `statement` declares a block-scoped name or cannot appear in a
/// single-statement context. Function declarations count (in a block they are
/// block-scoped), as do labeled function declarations and module declarations.
#[inline]
pub(super) fn is_lexical(ast: &Ast<'_>, mut statement: Stmt) -> bool {
    loop {
        match ast.kind_data(statement.node_id()) {
            NodeKindData::VariableDeclaration(declaration) => {
                return declaration.kind(ast) != VariableKind::Var;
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
            | NodeKindData::ExportAllDeclaration(_) => return true,
            NodeKindData::LabeledStatement(labeled) => statement = labeled.body(ast),
            _ => return false,
        }
    }
}

/// Joins statements that replace a removed statement into one statement.
///
/// `prefix`, the hoisted declarations and the side effects of the test, comes
/// first. A kept block is merged into the result unless it declares
/// block-scoped names, which could conflict with hoisted names. A
/// declaration is wrapped in a block of its own, because a function
/// declaration directly in an `if` behaves like one in a block, and the test
/// does not see its name.
pub(super) fn join(
    ast: &mut Ast<'_>,
    span: Span,
    prefix: impl IntoIterator<Item = Stmt>,
    kept: Option<Stmt>,
) -> Stmt {
    let mut statements: Vec<Stmt> = prefix.into_iter().collect();
    if let Some(kept) = kept {
        match ast.kind_data(kept.node_id()) {
            NodeKindData::BlockStatement(block)
                if !statements.is_empty()
                    && !block
                        .body(ast)
                        .iter()
                        .any(|id| is_lexical(ast, ast.get_node_in_sub_range(id))) =>
            {
                statements.extend(
                    block
                        .body(ast)
                        .iter()
                        .map(|id| ast.get_node_in_sub_range(id)),
                );
            }
            _ if !statements.is_empty() && is_lexical(ast, kept) => {
                let body = ast.add_sub_range([kept]);
                statements.push(ast.stmt_block_statement(kept.span(ast), body));
            }
            _ => statements.push(kept),
        }
    }
    match statements.as_slice() {
        [] => ast.stmt_empty_statement(span),
        [statement] if !is_lexical(ast, *statement) => *statement,
        _ => {
            let body = ast.add_sub_range(statements);
            ast.stmt_block_statement(span, body)
        }
    }
}

/// Whether replacing a callee, tag, or `delete` or `typeof` operand with
/// `expr` would change the call receiver or the operand reference.
pub(super) fn is_reference(ast: &Ast<'_>, expr: Expr) -> bool {
    matches!(
        ast.expr_data(skip_parentheses(ast, expr)),
        ExprData::IdentifierReference(_)
            | ExprData::MemberExpression(_)
            | ExprData::ChainExpression(_)
    )
}
