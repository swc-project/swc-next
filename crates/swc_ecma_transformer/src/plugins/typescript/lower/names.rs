use super::{TypeScriptAnalysis, TypeScriptLowerer};
use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{Ast, AstUtf8, AstWtf8, SymbolId};
use swc_next_ecma_semantic::ScopeModel;

impl<'ast> TypeScriptLowerer<'_, 'ast> {
    pub(super) fn fresh_uid(&mut self, base: &'ast str) -> AstUtf8 {
        self.ctx.generate_name(base, 2)
    }

    pub(super) fn container_parameter(&mut self, name: AstUtf8, symbol: SymbolId) -> AstUtf8 {
        let ast = &*self.ctx.ast;
        let owners = self.state.source_name_owners.get_or_insert_with(|| {
            reusable_parameters(ast, self.ctx.semantic(), &self.state.analysis)
        });
        let base = ast.get_utf8(name);
        if owners.get(base.as_bytes()) == Some(&symbol) {
            return name;
        }
        self.fresh_uid(base)
    }
}

// An enum or namespace wrapper can reuse its name only if every occurrence
// resolves to that symbol. Index just the names a wrapper might request.
fn reusable_parameters<'ast>(
    ast: &Ast<'ast>,
    semantic: &ScopeModel<'ast>,
    analysis: &TypeScriptAnalysis<'ast>,
) -> FxHashMap<&'ast [u8], SymbolId> {
    let mut owners = FxHashMap::default();
    // Most references have nothing to do with a wrapper. Test length and
    // first byte together before hashing. Collisions get an exact lookup.
    let mut initials = [0u64; 64];
    let bucket = |name: AstWtf8| name.len() as usize % 64;
    let initial =
        |key: &[u8]| 1u64.wrapping_shl(u32::from(key.first().copied().unwrap_or_default()));
    for (id, flags) in semantic.symbol_flags_slice().iter_enumerated() {
        if flags.in_namespace_space() && !analysis.const_enum_is_removable(id) {
            let name = semantic.symbol_name(id);
            let key = ast.get_wtf8(name).as_bytes();
            initials[bucket(name)] |= initial(key);
            owners.insert(key, id);
        }
    }
    let candidate = |name: AstWtf8| {
        let mask = initials[bucket(name)];
        let key = ast.get_wtf8(name).as_bytes();
        (mask & initial(key) != 0).then_some(key)
    };
    for (id, &name) in semantic.symbol_names().iter_enumerated() {
        if let Some(key) = candidate(name)
            && owners.get(key).is_some_and(|&owner| owner != id)
        {
            owners.remove(key);
        }
    }
    for id in semantic.additional_name_references() {
        let name = semantic.reference_names()[id];
        let Some(key) = candidate(name.into()) else {
            continue;
        };
        let Some(&owner) = owners.get(key) else {
            continue;
        };
        // Include unresolved reads so the generated parameter cannot capture
        // one. As in iter_references(), ignore detached reference entries.
        let reference = semantic.reference(id);
        if reference.symbol != Some(owner) && semantic.reference_of(reference.node).is_some() {
            owners.remove(key);
        }
    }
    owners
}
