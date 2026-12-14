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

use swc_next_ecma_ast::{Ast, BindingIdentifier, SymbolId, VariableDeclaration, VariableKind};
use swc_next_ecma_semantic::{Declaration, Semantic, SymbolFlags};

use super::{ScopeInfo, dead_code::collect_bindings};
use crate::{id_set::IdSet, node_flags::NodeFlags};

/// Records a `const` symbol as kept when its flags, dynamic visibility, or
/// global script declaration require it to stay `const`, or marks it in
/// `check_refs` so the reference scan checks for writes and export specifiers.
///
/// An assignment to a `const` throws, and dynamic lookup can try one. A `const`
/// in the global scope of a script can be assigned by another script. Exported
/// bindings, also those of export specifiers, are kept too, because tools that
/// read the module use their kind.
#[allow(clippy::too_many_arguments)]
pub(super) fn classify_const(
    semantic: &Semantic<'_>,
    scopes: &ScopeInfo,
    symbol: SymbolId,
    flags: SymbolFlags,
    is_dynamic: bool,
    is_module: bool,
    first_decl: Option<Declaration>,
    has_multiple_decls: bool,
    has_uses: bool,
    kept: &mut NodeFlags,
    check_refs: &mut IdSet<SymbolId>,
) -> bool {
    let keep = flags.contains(SymbolFlags::EXPORTED)
        || is_dynamic
        || (!is_module
            && if has_multiple_decls {
                semantic
                    .declarations(symbol)
                    .any(|declaration| scopes.is_global(declaration.scope))
            } else {
                first_decl.is_some_and(|declaration| scopes.is_global(declaration.scope))
            });
    if keep {
        for declaration in semantic.declarations(symbol) {
            kept.set_kept_const(declaration.node);
        }
        false
    } else if has_uses {
        check_refs.insert(symbol);
        true
    } else {
        false
    }
}

/// Changes a `const` declaration to `let` when no binding it declares is
/// kept. Without assignments, the two kinds behave the same, and `let`
/// declarations can join `let` declarations next to them.
pub(super) fn const_to_let(
    ast: &mut Ast<'_>,
    declaration: VariableDeclaration,
    flags: &NodeFlags,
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
    if !flags.has_kept_consts()
        || bindings
            .iter()
            .all(|binding| !flags.is_kept_const(binding.node_id()))
    {
        declaration.set_kind(ast, VariableKind::Let);
    }
}
