use super::TypeScriptLowerer;
use crate::context::StringId;
use swc_next_allocator::IndexVec;
use swc_next_ecma_ast::SymbolId;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SourceNameOwner {
    Unseen,
    Single(Option<SymbolId>),
    Conflict,
}

impl<'ast> TypeScriptLowerer<'_, 'ast> {
    pub(super) fn fresh_uid(&mut self, base: &'ast str) -> swc_next_ecma_ast::AstUtf8 {
        self.ctx.generate_name(base, 2)
    }

    fn can_reuse_source_name(
        &mut self,
        name: swc_next_ecma_ast::AstUtf8,
        symbol: SymbolId,
    ) -> bool {
        let (ast, semantic, interner) = self.ctx.source_names();
        // An enum or namespace wrapper can reuse its source name only if
        // every occurrence resolves to that symbol. Include free reads so
        // the generated parameter cannot capture one.
        let owners = self.state.source_name_owners.get_or_insert_with(|| {
            let mut owners = IndexVec::new();
            for (id, &name) in semantic.symbol_names().iter_enumerated() {
                let name_id = interner.intern_wtf8(ast, name);
                record_source_name_owner(&mut owners, name_id, Some(id));
            }
            let reference_names = semantic.reference_names();
            for entry in semantic.iter_references() {
                let id = interner.intern_utf8(ast, reference_names[entry.id]);
                record_source_name_owner(&mut owners, id, entry.reference.symbol);
            }
            owners
        });
        let id = interner.intern_utf8(ast, name);
        owners.get(id).copied() == Some(SourceNameOwner::Single(Some(symbol)))
    }

    pub(super) fn container_parameter(
        &mut self,
        name: swc_next_ecma_ast::AstUtf8,
        symbol: SymbolId,
    ) -> swc_next_ecma_ast::AstUtf8 {
        if self.can_reuse_source_name(name, symbol) {
            return name;
        }
        let base = self.ast_ref().get_utf8(name);
        self.fresh_uid(base)
    }
}

#[inline]
fn record_source_name_owner(
    owners: &mut IndexVec<StringId, SourceNameOwner>,
    id: StringId,
    owner: Option<SymbolId>,
) {
    if id.index() >= owners.len() {
        owners.resize(id.index() + 1, SourceNameOwner::Unseen);
    }
    match owners[id] {
        SourceNameOwner::Unseen => owners[id] = SourceNameOwner::Single(owner),
        SourceNameOwner::Single(existing) if existing == owner => {}
        SourceNameOwner::Single(_) | SourceNameOwner::Conflict => {
            owners[id] = SourceNameOwner::Conflict;
        }
    }
}
