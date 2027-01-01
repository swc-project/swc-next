use super::{TypeScriptAnalysis, TypeScriptLowerer};
use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{Ast, AstUtf8, SymbolId};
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
    // Lengths sharing a bit still go through the exact byte comparison.
    let mut lengths = 0u64;
    for (id, flags) in semantic.symbol_flags_slice().iter_enumerated() {
        if flags.in_namespace_space() && !analysis.const_enum_is_removable(id) {
            let name = semantic.symbol_name(id);
            lengths |= 1u64.wrapping_shl(name.len());
            owners.insert(ast.get_wtf8(name).as_bytes(), id);
        }
    }
    for (id, &name) in semantic.symbol_names().iter_enumerated() {
        if lengths & 1u64.wrapping_shl(name.len()) == 0 {
            continue;
        }
        let key = ast.get_wtf8(name).as_bytes();
        if owners.get(key).is_some_and(|&owner| owner != id) {
            owners.remove(key);
        }
    }
    for (id, &name) in semantic.reference_names().iter_enumerated() {
        if lengths & 1u64.wrapping_shl(name.len()) == 0 {
            continue;
        }
        let key = ast.get_utf8(name).as_bytes();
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
