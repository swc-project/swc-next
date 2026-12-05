use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{Ast, AstUtf8};

use super::{
    rename::{rename, renamer_single},
    resolver::context::Resolver,
};

/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_base/src/hygiene/mod.rs#L68>.
pub(crate) fn hygiene(ast: &mut Ast<'_>, resolver: &mut Resolver) {
    let renames = renamer_single(ast, resolver);
    if renames.is_empty() {
        return;
    }
    let mut interned = FxHashMap::with_capacity_and_hasher(renames.len(), Default::default());
    for (id, name) in renames {
        let atom: AstUtf8 = ast.add_utf8(&name);
        interned.insert(id, atom);
    }
    rename(ast, resolver, &interned);
}
