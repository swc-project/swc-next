use react_compiler::entrypoint::compile_result::BindingRenameInfo;
use react_compiler_ast::scope::ScopeInfo;
use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Ast, AstCtx, AstUtf8, BindingIdentifier, BindingProperty, ExportSpecifier, ExprData, GetSpan,
    IdentifierReference, JsxIdentifier, ModuleExportName, ModuleExportNameData, NodeId,
    NodeKindData, ObjectProperty, PropertyKeyData, VisitMut, VisitMutWith,
};

// Lowering renames some bindings in compiled functions. Apply the same rename
// to surviving references (including references inside opaque class bodies).
pub(super) fn apply_renames(ctx: &mut AstCtx, scopes: &ScopeInfo, renames: &[BindingRenameInfo]) {
    if renames.is_empty() {
        return;
    }
    let by_start: FxHashMap<_, _> = renames.iter().map(|r| (r.declaration_start, r)).collect();
    // SAFETY: Scope ids refer to this input AST. Conversion only appended nodes.
    let ast = unsafe { ctx.ast_mut() };
    let mut sites = FxHashMap::default();
    for (&id, binding) in &scopes.ref_node_id_to_binding {
        let b = &scopes.bindings[binding.0 as usize];
        if let Some(rename) = b.declaration_start.and_then(|s| by_start.get(&s))
            && b.name == rename.original
        {
            sites.insert(ast.span(id.into()).start, *rename);
        }
    }
    ast.root_program()
        .visit_mut_with(&mut Renamer { ast, sites });
}
struct Renamer<'s, 'a> {
    ast: &'s mut Ast<'a>,
    sites: FxHashMap<u32, &'s BindingRenameInfo>,
}
impl Renamer<'_, '_> {
    fn name(&mut self, id: NodeId, name: AstUtf8) -> Option<AstUtf8> {
        let rename = self.sites.get(&self.ast.span(id).start)?;
        (self.ast.get_utf8(name) == rename.original).then(|| self.ast.add_utf8(&rename.renamed))
    }
}
macro_rules! rename {
    ($method:ident,$node:ident) => {
        fn $method(&mut self, n: $node) -> Option<$node> {
            if let Some(s) = self.name(n.node_id(), n.name(self.ast)) {
                n.set_name(self.ast, s)
            }
            None
        }
    };
}
impl<'a> VisitMut<'a> for Renamer<'_, 'a> {
    fn ast(&mut self) -> &mut Ast<'a> {
        self.ast
    }
    rename!(visit_mut_identifier_reference, IdentifierReference);
    rename!(visit_mut_binding_identifier, BindingIdentifier);
    rename!(visit_mut_jsx_identifier, JsxIdentifier);
    fn visit_mut_export_specifier(&mut self, n: ExportSpecifier) -> Option<ExportSpecifier> {
        if let ModuleExportNameData::IdentifierName(i) =
            self.ast.module_export_name_data(n.local(self.ast))
            && let Some(name) = self.name(i.node_id(), i.name(self.ast))
        {
            let ident = self.ast.identifier_name(i.span(self.ast), name);
            n.set_local(self.ast, ModuleExportName::IdentifierName(ident))
        }
        None
    }
    fn visit_mut_object_property(&mut self, n: ObjectProperty) -> Option<ObjectProperty> {
        n.visit_mut_children_with(self);
        if n.shorthand(self.ast)
            && let ExprData::IdentifierReference(i) = self.ast.expr_data(n.value(self.ast))
            && let PropertyKeyData::IdentifierName(key) =
                self.ast.property_key_data(n.key(self.ast))
            && self.ast.get_utf8(key.name(self.ast)) != self.ast.get_utf8(i.name(self.ast))
        {
            n.set_shorthand(self.ast, false)
        }
        None
    }
    fn visit_mut_binding_property(&mut self, n: BindingProperty) -> Option<BindingProperty> {
        n.visit_mut_children_with(self);
        if n.shorthand(self.ast)
            && let PropertyKeyData::IdentifierName(key) =
                self.ast.property_key_data(n.key(self.ast))
        {
            let mut id = n.value(self.ast).node_id();
            if let NodeKindData::AssignmentPattern(p) = self.ast.kind_data(id) {
                id = p.left(self.ast).node_id()
            }
            let value = match self.ast.kind_data(id) {
                NodeKindData::BindingIdentifier(i) => i.name(self.ast),
                NodeKindData::IdentifierReference(i) => i.name(self.ast),
                _ => return None,
            };
            if self.ast.get_utf8(key.name(self.ast)) != self.ast.get_utf8(value) {
                n.set_shorthand(self.ast, false)
            }
        }
        None
    }
}
