use super::TypeScriptLowerer;
use crate::{intern::StringId, uid::UidGenerator};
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
        let ast = &mut *self.ast;
        let interner = &mut *self.interner;
        let semantic = self.semantic;
        let jsx = &self.options.jsx;
        let jsx_automatic = self.jsx_automatic;
        let uid = self.uid_generator.get_or_insert_with(|| {
            let mut uid = UidGenerator::new();
            for entry in semantic.iter_symbols() {
                uid.observe_wtf8(ast, interner, entry.symbol.name);
            }
            for &name in semantic.reference_names() {
                uid.observe_utf8(ast, interner, name);
            }
            if !jsx_automatic {
                for name in [
                    jsx.pragma.as_deref().unwrap_or("React.createElement"),
                    jsx.pragma_frag.as_deref().unwrap_or("React.Fragment"),
                ] {
                    uid.observe_str(interner, name.split('.').next().unwrap());
                }
            }
            uid
        });
        uid.next_name(ast, interner, base, 2)
    }

    fn can_reuse_source_name(
        &mut self,
        name: swc_next_ecma_ast::AstUtf8,
        symbol: SymbolId,
    ) -> bool {
        let ast = &*self.ast;
        let interner = &mut *self.interner;
        let semantic = self.semantic;
        let owners = self.source_name_owners.get_or_insert_with(|| {
            let mut owners = IndexVec::new();
            for entry in semantic.iter_symbols() {
                let id = interner.intern_wtf8(ast, entry.symbol.name);
                record_source_name_owner(&mut owners, id, Some(entry.id));
            }
            let reference_names = semantic.reference_names();
            for entry in semantic.iter_references() {
                let id = interner.intern_utf8(ast, reference_names[entry.id]);
                record_source_name_owner(&mut owners, id, entry.reference.resolution().symbol());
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
