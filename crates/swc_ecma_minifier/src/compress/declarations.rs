//! Rewrites never-reassigned `const` declarations to `let` (`const_to_let`).
//!
//! Shortens declarations and allows joining with adjacent `let` statements.
//! Keeps exports, global script bindings, and bindings visible to `eval`/`with`.
//!
//! ```js
//! // Before
//! function f() { const a = 1; let b = 2; return a + b; }
//!
//! // After
//! function f() { let a = 1, b = 2; return a + b; }
//! ```

use swc_next_ecma_ast::{
    Ast, BindingIdentifier, NodeId, NodeKind, VariableDeclaration, VariableKind,
};
use swc_next_ecma_semantic::{Semantic, SymbolFlags, scope::ScopeKind};

use super::dead_code::collect_bindings;
use crate::{dynamic::DynamicScopes, id_set::IdSet};

/// The bindings of `const` declarations that must stay `const`: an
/// assignment to one throws, and dynamic lookup can try one. A `const` in
/// the global scope of a script can be assigned by another script. Exported
/// bindings, also those of export specifiers, are kept too, because tools
/// that read the module use their kind.
pub(super) fn kept_consts(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    dynamic: &DynamicScopes,
) -> IdSet<NodeId> {
    let mut kept = IdSet::default();
    for entry in semantic.iter_symbols() {
        if !entry.symbol.flags.contains(SymbolFlags::CONST_VAR) {
            continue;
        }
        let keep = entry.symbol.flags.contains(SymbolFlags::EXPORTED)
            || dynamic.contains(semantic, entry.id)
            || semantic.uses(entry.id).iter().any(|id| {
                let reference = semantic.reference(*id);
                // An export specifier such as `export { a as b }` refers to
                // the binding with an identifier name.
                reference.flags.is_write()
                    || ast.node_kind(reference.node) == NodeKind::IdentifierName
            })
            || semantic
                .declarations(entry.id)
                .any(|declaration| semantic.scope(declaration.scope).kind == ScopeKind::Global);
        if keep {
            for declaration in semantic.declarations(entry.id) {
                kept.insert(declaration.node);
            }
        }
    }
    kept
}

/// Changes a `const` declaration to `let` when no binding it declares is
/// kept. Without assignments, the two kinds behave the same, and `let`
/// declarations can join `let` declarations next to them.
pub(super) fn const_to_let(
    ast: &mut Ast<'_>,
    declaration: VariableDeclaration,
    kept: &IdSet<NodeId>,
    bindings: &mut Vec<BindingIdentifier>,
) {
    if declaration.kind(ast) != VariableKind::Const || declaration.declare(ast) {
        return;
    }
    bindings.clear();
    for id in declaration.declarators(ast).iter() {
        let declarator = ast.get_node_in_sub_range(id);
        if collect_bindings(ast, declarator.id(ast), bindings).is_none() {
            return;
        }
    }
    if bindings
        .iter()
        .all(|binding| !kept.contains(binding.node_id()))
    {
        declaration.set_kind(ast, VariableKind::Let);
    }
}
